//! Ficha completa de una obra en cada fuente: AniList, IGDB, Simkl y Steam.
//!
//! `Err(Unreachable)` es un fallo de la fuente; una obra vacía, que respondió que no la tiene.
//! La diferencia importa: lo primero se reintenta pronto y lo segundo se guarda.

use std::{collections::HashSet, sync::LazyLock, time::Duration};

use chrono::{DateTime, Datelike};
use regex::Regex;
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};

use crate::{
    catalog_clients::{AniListClient, IgdbClient},
    work::{
        Airing, Link, NextEpisode, Person, PlayHours, Rating, RatingProvider, RelatedWork,
        Relation, Work, WorkKind,
    },
};

const TIMEOUT: Duration = Duration::from_secs(5);
const MAX_RELATED: usize = 24;
const MAX_SERIES: usize = 12;
const APP: &str = "app-name=glyphlog&app-version=1.0";
pub(crate) const USER_AGENT: &str = "glyphlog/1.0";

#[derive(Debug, PartialEq)]
pub(crate) struct Unreachable;

pub(crate) type Fetched = Result<Work, Unreachable>;

const ANILIST_WORK: &str = r#"
query ($id: Int!) {
    Media(id: $id) {
        type idMal siteUrl status format source season seasonYear startDate { year }
        episodes chapters volumes duration genres averageScore bannerImage coverImage { large }
        description(asHtml: false)
        nextAiringEpisode { episode airingAt }
        studios(isMain: true) { nodes { name } }
        staff(sort: RELEVANCE, perPage: 12) { edges { role node { name { full } } } }
        characters(sort: [ROLE, RELEVANCE], perPage: 12) {
            edges { node { name { full } } voiceActors(language: JAPANESE) { name { full } } }
        }
        trailer { id site }
        externalLinks { site url type isDisabled }
        relations { edges { relationType(version: 2) node {
            id type format title { english romaji } season seasonYear startDate { year }
            episodes chapters coverImage { large }
        } } }
    }
}"#;

impl AniListClient {
    pub(crate) async fn work(&self, http: &Client, id: &str) -> Fetched {
        let Ok(id) = id.parse::<i32>() else {
            return Ok(Work::default());
        };
        let response = http
            .post(&self.url)
            .timeout(TIMEOUT)
            .json(&json!({
                "query": ANILIST_WORK,
                "variables": {"id": id},
            }))
            .send()
            .await
            .map_err(|_| Unreachable)?;
        // AniList responde 404 a un id que no existe.
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(Work::default());
        }
        let body = json_body(response).await?;
        match &body["data"]["Media"] {
            media @ Value::Object(_) => Ok(parse_anilist(media)),
            _ => Err(Unreachable),
        }
    }
}

fn parse_anilist(media: &Value) -> Work {
    let staff = || media["staff"]["edges"].as_array().into_iter().flatten();
    let is_anime = media["type"] == "ANIME";
    let people = if is_anime {
        list(&media["characters"]["edges"], |edge| {
            Some(Person {
                name: text(&edge["voiceActors"][0]["name"]["full"])?,
                role: text(&edge["node"]["name"]["full"])?,
            })
        })
    } else {
        staff()
            .filter_map(|edge| {
                Some(Person {
                    name: text(&edge["node"]["name"]["full"])?,
                    role: text(&edge["role"])?,
                })
            })
            .filter(|person| is_author(&person.role))
            .collect()
    };
    let mut watch: Vec<Link> = Vec::new();
    for link in media["externalLinks"].as_array().into_iter().flatten() {
        if link["type"] == "STREAMING"
            && link["isDisabled"] != true
            && let (Some(name), Some(url)) = (text(&link["site"]), web_url(&link["url"]))
            && watch.iter().all(|known| known.name != name)
        {
            watch.push(Link { name, url });
        }
    }
    Work {
        url: web_url(&media["siteUrl"]),
        kind: Some(if is_anime {
            WorkKind::Anime
        } else {
            WorkKind::Manga
        }),
        cover_image: web_url(&media["coverImage"]["large"]),
        banner_image: web_url(&media["bannerImage"]),
        synopsis: text(&media["description"]).and_then(|html| plain_text(&html)),
        genres: list(&media["genres"], text),
        year: anilist_year(media),
        season: text(&media["season"]).map(|season| season.to_ascii_lowercase()),
        airing: match media["status"].as_str() {
            Some("FINISHED") => Some(Airing::Finished),
            Some("RELEASING") => Some(Airing::Releasing),
            Some("NOT_YET_RELEASED") => Some(Airing::Upcoming),
            Some("CANCELLED") => Some(Airing::Cancelled),
            Some("HIATUS") => Some(Airing::Hiatus),
            _ => None,
        },
        origin: text(&media["source"]).map(|origin| origin.to_ascii_lowercase()),
        format: text(&media["format"]).map(|format| format.to_ascii_lowercase()),
        total: positive(&media[if is_anime { "episodes" } else { "chapters" }]),
        volumes: positive(&media["volumes"]),
        minutes: positive(&media["duration"]),
        next_episode: positive(&media["nextAiringEpisode"]["episode"]).and_then(|number| {
            let airs_at = media["nextAiringEpisode"]["airingAt"].as_i64()?;
            Some(NextEpisode {
                number,
                airs_at: DateTime::from_timestamp(airs_at, 0)?,
            })
        }),
        studios: list(&media["studios"]["nodes"], |studio| text(&studio["name"])),
        directors: staff()
            .filter(|edge| edge["role"] == "Director")
            .filter_map(|edge| text(&edge["node"]["name"]["full"]))
            .collect(),
        people,
        ratings: rating(&media["averageScore"], RatingProvider::AniList, 100, None)
            .into_iter()
            .collect(),
        watch,
        trailer_url: text(&media["trailer"]["id"])
            .and_then(|id| video_url(media["trailer"]["site"].as_str()?, &id)),
        related: list(&media["relations"]["edges"], anilist_relation),
        pages: positive(&media["idMal"])
            .map(|id| Link {
                name: "MyAnimeList".into(),
                url: format!(
                    "https://myanimelist.net/{}/{id}",
                    if is_anime { "anime" } else { "manga" }
                ),
            })
            .into_iter()
            .collect(),
        ..Work::default()
    }
}

/// AniList mezcla autores con traductores, rotulistas y editores de cada país.
fn is_author(role: &str) -> bool {
    let role = role.split(" (").next().unwrap_or(role);
    [
        "Story",
        "Art",
        "Story & Art",
        "Original Story",
        "Original Creator",
        "Illustration",
    ]
    .contains(&role)
}

fn anilist_year(media: &Value) -> Option<i32> {
    let year = positive(&media["seasonYear"]).or_else(|| positive(&media["startDate"]["year"]))?;
    i32::try_from(year).ok()
}

fn anilist_relation(edge: &Value) -> Option<RelatedWork> {
    let node = &edge["node"];
    let relation = match edge["relationType"].as_str()? {
        "SOURCE" => Relation::Source,
        "PREQUEL" => Relation::Prequel,
        "SEQUEL" => Relation::Sequel,
        "PARENT" => Relation::Parent,
        "SIDE_STORY" => Relation::SideStory,
        "SPIN_OFF" => Relation::SpinOff,
        "ADAPTATION" => Relation::Adaptation,
        "ALTERNATIVE" => Relation::Alternative,
        "SUMMARY" => Relation::Summary,
        "COMPILATION" | "CONTAINS" => Relation::Compilation,
        // Compartir un personaje (anuncios, videoclips, cruces) no la hace relacionada.
        "CHARACTER" => return None,
        _ => Relation::Other,
    };
    if node["format"] == "MUSIC" {
        return None;
    }
    let (kind, total) = match node["type"].as_str()? {
        "ANIME" => (WorkKind::Anime, "episodes"),
        "MANGA" => (WorkKind::Manga, "chapters"),
        _ => return None,
    };
    let mut titles = [&node["title"]["english"], &node["title"]["romaji"]]
        .into_iter()
        .filter_map(text);
    Some(RelatedWork {
        relation,
        kind,
        external_id: positive(&node["id"])?.to_string(),
        title: titles.next()?,
        other_titles: titles.collect(),
        year: anilist_year(node),
        season: text(&node["season"])
            .filter(|_| kind == WorkKind::Anime)
            .map(|season| season.to_ascii_lowercase()),
        cover_image: web_url(&node["coverImage"]["large"]),
        progress_total: positive(&node[total]),
    })
}

const IGDB_RELATIONS: [(&str, Relation); 6] = [
    ("dlcs", Relation::Dlc),
    ("expansions", Relation::Expansion),
    ("standalone_expansions", Relation::Expansion),
    ("remakes", Relation::Remake),
    ("remasters", Relation::Remaster),
    ("collections.games", Relation::Series),
];

impl IgdbClient {
    /// Sin respuesta sobre las horas, valen las que ya se conocían: el resto de la ficha no espera.
    pub(crate) async fn work(&self, http: &Client, id: &str, known: &Work) -> Fetched {
        if !id.bytes().all(|byte| byte.is_ascii_digit()) {
            return Ok(Work::default());
        }
        let related: String = IGDB_RELATIONS
            .iter()
            .map(|(field, _)| *field)
            .chain(["parent_game"])
            .map(|field| {
                format!(
                    ",{field}.name,{field}.first_release_date,{field}.cover.image_id,\
                     {field}.total_rating_count,{field}.version_parent"
                )
            })
            .collect();
        let games = format!(
            "fields name,url,summary,first_release_date,genres.name,game_modes.name,\
             platforms.name,cover.image_id,artworks.image_id,screenshots.image_id,\
             rating,rating_count,aggregated_rating,aggregated_rating_count,\
             involved_companies.developer,involved_companies.publisher,\
             involved_companies.company.name,videos.name,videos.video_id,\
             websites.url,websites.type,external_games.uid,\
             external_games.external_game_source{related}; where id = {id};"
        );
        let times = format!("fields hastily,normally,completely; where game_id = {id};");
        let (games, times) = tokio::join!(
            self.query(http, &self.games_url, games),
            self.query(http, &self.time_to_beats_url, times),
        );
        let games = games.ok_or(Unreachable)?;
        let Some(game) = games.first() else {
            return Ok(Work::default());
        };
        let mut work = parse_igdb(game, id);
        work.hours = match times {
            Some(times) => times.first().and_then(play_hours),
            None => known.hours,
        };
        Ok(work)
    }
}

fn play_hours(times: &Value) -> Option<PlayHours> {
    // Segundos → horas con un decimal: IGDB hace medias, más precisión no significa nada.
    let hours = |field: &str| {
        let seconds = times[field].as_u64().filter(|seconds| *seconds > 0)?;
        Some((seconds as f64 / 360.0).round() / 10.0)
    };
    let found = PlayHours {
        story: hours("hastily"),
        extras: hours("normally"),
        complete: hours("completely"),
    };
    (found.story.is_some() || found.extras.is_some() || found.complete.is_some()).then_some(found)
}

fn parse_igdb(game: &Value, id: &str) -> Work {
    let companies = |role: &str| {
        list(&game["involved_companies"], |company| {
            (company[role] == true).then(|| text(&company["company"]["name"]))?
        })
    };
    let banner = [&game["artworks"], &game["screenshots"]]
        .into_iter()
        .find_map(|images| text(&images[0]["image_id"]))
        .map(|image| igdb_image("t_1080p", &image));
    let videos = || game["videos"].as_array().into_iter().flatten();
    let trailer = videos()
        .find(|video| text(&video["name"]).is_some_and(|name| name.contains("Trailer")))
        .or_else(|| videos().next());
    Work {
        url: web_url(&game["url"]),
        cover_image: igdb_cover(game),
        banner_image: banner,
        synopsis: text(&game["summary"]),
        genres: list(&game["genres"], |genre| text(&genre["name"])),
        year: igdb_year(game),
        studios: companies("developer"),
        publishers: companies("publisher"),
        platforms: list(&game["platforms"], |platform| text(&platform["name"])),
        game_modes: list(&game["game_modes"], |mode| text(&mode["name"])),
        ratings: [
            ("aggregated_rating", RatingProvider::IgdbCritics),
            ("rating", RatingProvider::IgdbUsers),
        ]
        .into_iter()
        .filter_map(|(field, provider)| {
            let votes = game[format!("{field}_count")].as_u64();
            rating(&game[field], provider, 100, votes)
        })
        .collect(),
        watch: igdb_stores(game),
        trailer_url: trailer
            .and_then(|video| text(&video["video_id"]))
            .and_then(|id| video_url("youtube", &id)),
        related: igdb_related(game, id),
        steam_id: game["external_games"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|external| external["external_game_source"] == 1)
            .filter_map(|external| external["uid"].as_str()?.parse().ok())
            // Las demos y ediciones posteriores tienen un id mayor que el juego.
            .min(),
        ..Work::default()
    }
}

/// Tiendas entre las webs del juego, por el identificador de tipo de IGDB.
fn igdb_stores(game: &Value) -> Vec<Link> {
    const STORES: [(u64, &str); 7] = [
        (13, "Steam"),
        (17, "GOG"),
        (16, "Epic Games"),
        (24, "Nintendo"),
        (23, "PlayStation"),
        (22, "Xbox"),
        (15, "itch.io"),
    ];
    STORES
        .into_iter()
        .filter_map(|(kind, name)| {
            let site = game["websites"]
                .as_array()?
                .iter()
                .find(|site| site["type"] == kind)?;
            Some(Link {
                name: name.into(),
                url: web_url(&site["url"])?,
            })
        })
        .collect()
}

fn igdb_related(game: &Value, own_id: &str) -> Vec<RelatedWork> {
    let mut related: Vec<RelatedWork> = Vec::new();
    let mut add = |item: &Value, relation| {
        let Some(external_id) = positive(&item["id"]).map(|id| id.to_string()) else {
            return;
        };
        // Las ediciones (`version_parent`) son el mismo juego con otro nombre.
        if external_id == own_id
            || !item["version_parent"].is_null()
            || related.iter().any(|known| known.external_id == external_id)
        {
            return;
        }
        if let Some(title) = text(&item["name"]) {
            related.push(RelatedWork {
                relation,
                kind: WorkKind::Game,
                external_id,
                title,
                other_titles: Vec::new(),
                year: igdb_year(item),
                season: None,
                cover_image: igdb_cover(item),
                progress_total: None,
            });
        }
    };
    add(&game["parent_game"], Relation::Parent);
    for (field, relation) in IGDB_RELATIONS {
        if relation != Relation::Series {
            for item in game[field].as_array().into_iter().flatten() {
                add(item, relation);
            }
        }
    }
    // Una saga puede tener cientos de juegos: se quedan los más conocidos, por fecha.
    let mut series: Vec<&Value> = game["collections"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|series| series["games"].as_array().into_iter().flatten())
        .filter(|item| {
            item["version_parent"].is_null()
                && item["first_release_date"].is_i64()
                && positive(&item["id"]).is_some_and(|id| id.to_string() != own_id)
        })
        .collect();
    series.sort_by_key(|item| std::cmp::Reverse(item["total_rating_count"].as_u64()));
    let mut seen = HashSet::new();
    series.retain(|item| seen.insert(item["id"].as_u64()));
    series.truncate(MAX_SERIES);
    series.sort_by_key(|item| item["first_release_date"].as_i64());
    for item in series {
        add(item, Relation::Series);
    }
    related.truncate(MAX_RELATED);
    related
}

fn igdb_year(game: &Value) -> Option<i32> {
    Some(DateTime::from_timestamp(game["first_release_date"].as_i64()?, 0)?.year())
}

fn igdb_cover(game: &Value) -> Option<String> {
    text(&game["cover"]["image_id"]).map(|image| igdb_image("t_cover_big", &image))
}

fn igdb_image(size: &str, image: &str) -> String {
    format!("https://images.igdb.com/igdb/image/upload/{size}/{image}.jpg")
}

/// Simkl, solo con el identificador de la aplicación: nadie inicia sesión allí.
pub(crate) struct SimklClient {
    pub(crate) base_url: String,
    pub(crate) client_id: String,
}

impl SimklClient {
    pub(crate) fn is_configured(&self) -> bool {
        !self.client_id.is_empty()
    }

    /// `known_id` evita `/redirect`, que Simkl limita, cuando ya se sabe qué obra es.
    /// `lookup` es el id de AniList de un anime o el de IMDb de una serie o película.
    pub(crate) async fn work(
        &self,
        http: &Client,
        kind: WorkKind,
        lookup: &str,
        known_id: Option<u64>,
    ) -> Fetched {
        let (group, catalog) = match kind {
            WorkKind::Series => ("tv", "imdb"),
            WorkKind::Movie => ("movies", "imdb"),
            _ => ("anime", "anilist"),
        };
        let id = match known_id {
            Some(id) => id,
            None => match self.resolve(http, group, catalog, lookup).await? {
                Some(id) => id,
                None => return Ok(Work::default()),
            },
        };
        let response = self.get(http, &format!("/{group}/{id}"), &[]).await?;
        // Un id desconocido llega como una lista vacía con estado 200.
        let body = json_body(response).await?;
        Ok(if body.is_object() {
            parse_simkl(&body, group, id)
        } else {
            Work::default()
        })
    }

    async fn resolve(
        &self,
        http: &Client,
        group: &str,
        catalog: &str,
        id: &str,
    ) -> Result<Option<u64>, Unreachable> {
        let query = [("to", "simkl"), (catalog, id)];
        let response = self.get(http, "/redirect", &query).await?;
        let status = response.status();
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_redirection() {
            return Err(Unreachable);
        }
        // https://simkl.com/{grupo}/{id}/{slug}. Cualquier otro destino es que no la encontró.
        Ok(response
            .headers()
            .get(header::LOCATION)
            .and_then(|location| location.to_str().ok())
            .and_then(|location| location.split_once(&format!("/{group}/")))
            .and_then(|(_, path)| path.split('/').next()?.parse().ok()))
    }

    async fn get(
        &self,
        http: &Client,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<reqwest::Response, Unreachable> {
        http.get(format!("{}{path}?{APP}", self.base_url))
            .query(&[("client_id", self.client_id.as_str())])
            .query(query)
            .header(header::USER_AGENT, USER_AGENT)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|_| Unreachable)
    }
}

fn parse_simkl(body: &Value, group: &str, id: u64) -> Work {
    let slug = text(&body["ids"]["slug"]).unwrap_or_default();
    let ratings = [
        ("imdb", RatingProvider::Imdb),
        ("mal", RatingProvider::MyAnimeList),
        ("simkl", RatingProvider::Simkl),
    ]
    .into_iter()
    .filter_map(|(key, provider)| {
        let score = &body["ratings"][key];
        rating(&score["rating"], provider, 10, score["votes"].as_u64())
    })
    .collect();
    Work {
        url: Some(format!("https://simkl.com/{group}/{id}/{slug}")),
        ratings,
        pages: text(&body["ids"]["imdb"])
            .filter(|id| id.starts_with("tt") && id[2..].bytes().all(|b| b.is_ascii_digit()))
            .map(|id| Link {
                name: "IMDb".into(),
                url: format!("https://www.imdb.com/title/{id}/"),
            })
            .into_iter()
            .collect(),
        simkl_id: Some(id),
        ..Work::default()
    }
}

pub(crate) struct SteamClient {
    pub(crate) base_url: String,
}

impl SteamClient {
    pub(crate) async fn reviews(&self, http: &Client, app: u64) -> Fetched {
        let response = http
            .get(format!(
                "{}/IUserReviewsService/GetAppReviews/v1/?appid={app}",
                self.base_url
            ))
            .header(header::USER_AGENT, USER_AGENT)
            .timeout(TIMEOUT)
            .send()
            .await
            .map_err(|_| Unreachable)?;
        let body = json_body(response).await?;
        let summary = &body["response"]["query_summary"];
        let total = summary["total_reviews"].as_u64().unwrap_or(0);
        let positive = summary["total_positive"].as_u64().unwrap_or(0);
        if total == 0 {
            return Ok(Work::default());
        }
        Ok(Work {
            url: Some(format!("https://store.steampowered.com/app/{app}")),
            ratings: vec![Rating {
                provider: RatingProvider::Steam,
                value: (positive as f64 * 100.0 / total as f64).round(),
                scale: 100,
                votes: Some(total),
            }],
            steam_id: Some(app),
            ..Work::default()
        })
    }
}

async fn json_body(response: reqwest::Response) -> Result<Value, Unreachable> {
    if response.status() != StatusCode::OK {
        return Err(Unreachable);
    }
    response.json().await.map_err(|_| Unreachable)
}

fn list<T>(items: &Value, parse: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    items
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse)
        .collect()
}

pub(crate) fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn positive(value: &Value) -> Option<u32> {
    u32::try_from(value.as_u64()?)
        .ok()
        .filter(|value| *value > 0)
}

/// Las direcciones acaban en enlaces e imágenes de la ficha: solo se aceptan páginas web.
pub(crate) fn web_url(value: &Value) -> Option<String> {
    text(value).filter(|url| url.starts_with("https://") || url.starts_with("http://"))
}

fn rating(
    value: &Value,
    provider: RatingProvider,
    scale: u8,
    votes: Option<u64>,
) -> Option<Rating> {
    let value = value.as_f64().filter(|value| *value > 0.0)?;
    Some(Rating {
        provider,
        value: (value * 10.0).round() / 10.0,
        scale,
        votes,
    })
}

fn video_url(site: &str, id: &str) -> Option<String> {
    if !id
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
    {
        return None;
    }
    match site {
        "youtube" => Some(format!("https://www.youtube.com/watch?v={id}")),
        "dailymotion" => Some(format!("https://www.dailymotion.com/video/{id}")),
        _ => None,
    }
}

/// Las sinopsis de AniList traen etiquetas HTML y destripes marcados con `~!…!~`.
fn plain_text(html: &str) -> Option<String> {
    static SPOILER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)~!.*?!~").unwrap());
    static BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<br\s*/?>").unwrap());
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"</?[a-zA-Z][^>]*>").unwrap());
    static BLANK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\n\s*\n\s*").unwrap());
    let text = SPOILER.replace_all(html, "");
    let text = BREAK.replace_all(&text, "\n");
    let text = TAG.replace_all(&text, "");
    let text = html_escape::decode_html_entities(&text);
    let text = BLANK.replace_all(text.trim(), "\n\n").into_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
#[path = "work_clients_tests.rs"]
mod tests;
