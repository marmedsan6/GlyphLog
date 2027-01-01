//! Trakt: búsqueda y ficha de series y películas, y sus imágenes.
//!
//! Solo usa el identificador de la aplicación: nadie inicia sesión allí. Trakt prohíbe enlazar
//! sus imágenes, así que pasan por nuestra API, que las guarda (`catalog_image.rs`).

use std::time::Duration;

use chrono::{DateTime, Utc};
use futures_util::future::join_all;
use reqwest::{Client, StatusCode, header};
use serde_json::Value;

use crate::{
    catalog_clients::SearchResult,
    catalog_image::ImageSigner,
    entry_repository::{EntryType, ReleaseStatus},
    external_search::TtlCache,
    work::{
        Airing, Link, Person, Rating, RatingProvider, RelatedWork, Relation, Work, WorkKind,
        WorkSeason,
    },
    work_clients::{Fetched, USER_AGENT, Unreachable, text, web_url},
};

const TIMEOUT: Duration = Duration::from_secs(6);
const DAY: Duration = Duration::from_secs(24 * 3600);
const MAX_RESULTS: &str = "6";
const MAX_RELATED: &str = "8";
const MAX_CAST: usize = 12;
/// La temporada más larga que da Trakt ronda los 300. Muy por encima, el dato está roto.
const MAX_SEASON_EPISODES: u64 = 10_000;

/// Título y sinopsis en español. Sin traducción, los campos quedan vacíos.
#[derive(Clone, Default)]
struct Translation {
    title: Option<String>,
    synopsis: Option<String>,
}

pub(crate) struct TraktClient {
    pub(crate) base_url: String,
    pub(crate) client_id: String,
    images: ImageSigner,
    translations: TtlCache<Translation>,
    /// Obras encontradas por su id de IMDb o TMDB. Vacío: Trakt no la tiene.
    found: TtlCache<Option<SearchResult>>,
}

/// Cómo llaman otros catálogos a una serie o película.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct ScreenIds {
    pub(crate) imdb: Option<String>,
    pub(crate) tmdb: Option<String>,
}

fn found_key(kind: WorkKind, ids: &ScreenIds) -> String {
    format!("{}::{ids:?}", path(kind))
}

/// Trakt separa la numeración y las rutas de series y películas.
fn path(kind: WorkKind) -> &'static str {
    match kind {
        WorkKind::Movie => "movies",
        _ => "shows",
    }
}

impl TraktClient {
    pub(crate) fn new(base_url: String, client_id: String, images: ImageSigner) -> Self {
        Self {
            base_url,
            client_id,
            images,
            translations: TtlCache::new(5000, DAY),
            found: TtlCache::new(10_000, DAY),
        }
    }

    pub(crate) fn is_configured(&self) -> bool {
        !self.client_id.is_empty()
    }

    /// `None` en `kind` busca series y películas a la vez, por relevancia.
    pub(crate) async fn search(
        &self,
        http: &Client,
        query: &str,
        kind: Option<WorkKind>,
    ) -> Option<Vec<SearchResult>> {
        let types = match kind {
            Some(WorkKind::Series) => "show",
            Some(WorkKind::Movie) => "movie",
            _ => "movie,show",
        };
        let query = [
            ("query", query),
            ("extended", "full"),
            ("limit", MAX_RESULTS),
        ];
        let body = self
            .get(http, &format!("/search/{types}"), &query)
            .await
            .ok()??;
        let found = body.as_array()?.iter().filter_map(|row| {
            let kind = match row["type"].as_str()? {
                "movie" => WorkKind::Movie,
                "show" => WorkKind::Series,
                _ => return None,
            };
            let item = &row[row["type"].as_str()?];
            Some((kind, id(item)?, item))
        });
        Some(join_all(found.map(|(kind, id, item)| self.result(http, kind, id, item))).await)
    }

    pub(crate) async fn result(
        &self,
        http: &Client,
        kind: WorkKind,
        id: u64,
        item: &Value,
    ) -> SearchResult {
        let translation = self.translation(http, kind, id, item).await;
        SearchResult {
            title: title(item, translation.title),
            year: item["year"].as_i64(),
            cover_image: self.image(item, kind, id, "poster"),
            entry_type: kind.into(),
            source: "Trakt",
            // El total de una serie sale de sus temporadas y lo pone la API al añadirla.
            progress_total: None,
            slug: None,
            genres: genres(item),
            season: None,
            external_id: Some(id.to_string()),
            release_status: Some(release_status(kind, item)),
            original_title: text(&item["title"]),
        }
    }

    /// Lo que ya se preguntó con `find`, sin salir a la red.
    pub(crate) fn already_found(
        &self,
        kind: WorkKind,
        ids: &ScreenIds,
    ) -> Option<Option<SearchResult>> {
        self.found.get(&found_key(kind, ids))
    }

    /// La misma obra a partir del id que le dan otros. `Ok(None)` es que Trakt no la tiene.
    pub(crate) async fn find(
        &self,
        http: &Client,
        kind: WorkKind,
        ids: &ScreenIds,
    ) -> Result<Option<SearchResult>, Unreachable> {
        let name = match kind {
            WorkKind::Movie => "movie",
            _ => "show",
        };
        let mut found = None;
        let known = [("imdb", &ids.imdb), ("tmdb", &ids.tmdb)];
        for (catalog, id) in known
            .iter()
            .filter_map(|(name, id)| Some((name, id.as_ref()?)))
        {
            let query = [("type", name), ("extended", "full")];
            let body = self
                .get(http, &format!("/search/{catalog}/{id}"), &query)
                .await?
                .unwrap_or_default();
            // Trakt no siempre respeta el tipo pedido, y su id de IMDb puede no ser el mismo.
            let rows = body.as_array().into_iter().flatten();
            let item = rows
                .filter(|row| row["type"] == name)
                .map(|row| &row[name])
                .find(|item| match &item["ids"][catalog] {
                    Value::String(own) => own == id,
                    own => own.as_u64().is_some_and(|own| id.parse() == Ok(own)),
                });
            if let Some((id, item)) = item.and_then(|item| Some((self::id(item)?, item))) {
                found = Some(self.result(http, kind, id, item).await);
                break;
            }
        }
        self.found.insert(found_key(kind, ids), found.clone());
        Ok(found)
    }

    pub(crate) async fn work(&self, http: &Client, kind: WorkKind, id: &str) -> Fetched {
        let Ok(id) = id.parse::<u64>() else {
            return Ok(Work::default());
        };
        let root = format!("/{}/{id}", path(kind));
        let full = [("extended", "full")];
        let Some(item) = self.get(http, &root, &full).await? else {
            return Ok(Work::default());
        };
        let (people_path, related_path) = (format!("{root}/people"), format!("{root}/related"));
        let seasons_path = format!("{root}/seasons");
        let related_query = [("extended", "full"), ("limit", MAX_RELATED)];
        let seasons = async {
            match kind {
                WorkKind::Movie => Ok(None),
                _ => {
                    let query = [("extended", "full,episodes")];
                    self.get(http, &seasons_path, &query).await
                }
            }
        };
        let (translation, seasons, people, related) = tokio::join!(
            self.translation(http, kind, id, &item),
            seasons,
            self.get(http, &people_path, &[]),
            self.get(http, &related_path, &related_query),
        );
        // Sin temporadas el progreso no tiene sentido; sin reparto o relacionadas, sí.
        let seasons = match kind {
            WorkKind::Movie => Vec::new(),
            _ => parse_seasons(&seasons?.unwrap_or_default(), Utc::now()).ok_or(Unreachable)?,
        };
        let related = self
            .related(http, kind, &related.ok().flatten().unwrap_or_default())
            .await;
        let people = people.ok().flatten().unwrap_or_default();
        Ok(self.compose(kind, id, &item, translation, seasons, &people, related))
    }

    #[allow(clippy::too_many_arguments)]
    fn compose(
        &self,
        kind: WorkKind,
        id: u64,
        item: &Value,
        translation: Translation,
        seasons: Vec<WorkSeason>,
        people: &Value,
        related: Vec<RelatedWork>,
    ) -> Work {
        let slug = text(&item["ids"]["slug"]).unwrap_or_else(|| id.to_string());
        let imdb_id = text(&item["ids"]["imdb"])
            .filter(|id| id.starts_with("tt") && id[2..].bytes().all(|b| b.is_ascii_digit()));
        let translated = translation.synopsis.is_some() || item["language"] == "es";
        let total = match kind {
            WorkKind::Movie => Some(1),
            _ => Some(seasons.iter().map(|season| season.episodes).sum()).filter(|sum| *sum > 0),
        };
        Work {
            url: Some(format!("https://trakt.tv/{}/{slug}", path(kind))),
            kind: Some(kind),
            cover_image: self.image(item, kind, id, "poster"),
            banner_image: self.image(item, kind, id, "fanart"),
            synopsis: translation.synopsis.or_else(|| text(&item["overview"])),
            synopsis_in_spanish: translated,
            genres: genres(item),
            year: item["year"].as_i64().and_then(|year| year.try_into().ok()),
            airing: airing(kind, item),
            total,
            minutes: number(&item["runtime"]),
            studios: text(&item["network"]).into_iter().collect(),
            directors: directors(people),
            people: cast(people),
            ratings: item["rating"]
                .as_f64()
                .filter(|value| *value > 0.0)
                .map(|value| Rating {
                    provider: RatingProvider::Trakt,
                    value: (value * 10.0).round() / 10.0,
                    scale: 10,
                    votes: item["votes"].as_u64(),
                })
                .into_iter()
                .collect(),
            trailer_url: web_url(&item["trailer"]),
            pages: imdb_id
                .iter()
                .map(|id| Link {
                    name: "IMDb".into(),
                    url: format!("https://www.imdb.com/title/{id}/"),
                })
                .collect(),
            related,
            imdb_id,
            seasons,
            ..Work::default()
        }
    }

    async fn related(&self, http: &Client, kind: WorkKind, items: &Value) -> Vec<RelatedWork> {
        let items = items.as_array().into_iter().flatten();
        join_all(
            items
                .filter_map(|item| Some((id(item)?, item)))
                .map(async |(id, item)| {
                    let translation = self.translation(http, kind, id, item).await;
                    RelatedWork {
                        relation: Relation::Similar,
                        kind,
                        external_id: id.to_string(),
                        title: title(item, translation.title),
                        other_titles: text(&item["title"]).into_iter().collect(),
                        year: item["year"].as_i64().and_then(|year| year.try_into().ok()),
                        season: None,
                        cover_image: self.image(item, kind, id, "poster"),
                        progress_total: None,
                    }
                }),
        )
        .await
    }

    /// Una traducción que no llega no estropea el resto: queda el texto original.
    async fn translation(
        &self,
        http: &Client,
        kind: WorkKind,
        id: u64,
        item: &Value,
    ) -> Translation {
        let has_spanish = item["available_translations"]
            .as_array()
            .is_none_or(|languages| languages.iter().any(|language| language == "es"));
        if !has_spanish {
            return Translation::default();
        }
        let key = format!("{}/{id}", path(kind));
        if let Some(found) = self.translations.get(&key) {
            return found;
        }
        let Ok(body) = self
            .get(http, &format!("/{key}/translations/es"), &[])
            .await
        else {
            return Translation::default();
        };
        let translation = parse_translation(&body.unwrap_or_default());
        self.translations.insert(key, translation.clone());
        translation
    }

    fn image(&self, item: &Value, kind: WorkKind, id: u64, name: &str) -> Option<String> {
        item["images"][name]
            .as_array()
            .is_some_and(|images| !images.is_empty())
            .then(|| self.images.path(path(kind), id, name))
    }

    /// `Ok(None)` es que Trakt no tiene esa obra.
    async fn get(
        &self,
        http: &Client,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Option<Value>, Unreachable> {
        let response = self
            .request(http, path)
            .query(query)
            .send()
            .await
            .map_err(|_| Unreachable)?;
        match response.status() {
            StatusCode::OK => response.json().await.map(Some).map_err(|_| Unreachable),
            StatusCode::NOT_FOUND => Ok(None),
            _ => Err(Unreachable),
        }
    }

    fn request(&self, http: &Client, path: &str) -> reqwest::RequestBuilder {
        http.get(format!("{}{path}", self.base_url))
            .header("trakt-api-key", &self.client_id)
            .header("trakt-api-version", "2")
            .header(header::USER_AGENT, USER_AGENT)
            .timeout(TIMEOUT)
    }

    pub(crate) async fn listing(
        &self,
        http: &Client,
        q: &crate::listing_service::ListingQuery,
        page: usize,
    ) -> Result<crate::listing_service::Batch, crate::discover_cache::LoadError> {
        use crate::{
            discover_cache::LoadError::Failed,
            listing_service::{BATCH, Batch},
        };
        if !self.is_configured() {
            return Err(Failed);
        }
        let series = q.r#type == EntryType::Series;
        let mut req = if q.month.is_some() {
            let range = q.range();
            let kind = if series { "shows/new" } else { "movies" };
            self.request(
                http,
                &format!(
                    "/calendars/all/{kind}/{}/{}",
                    range.from,
                    (range.to - range.from).num_days()
                ),
            )
        } else {
            let kind = if series { "shows" } else { "movies" };
            self.request(http, &format!("/{kind}/popular")).query(&[
                ("years", q.year.ok_or(Failed)? as usize),
                ("limit", BATCH),
                ("page", page),
            ])
        }
        .query(&[("extended", "full")]);
        if let Some(g) = q.genre_filter() {
            req = req.query(&[("genres", g)])
        }
        let response = req
            .send()
            .await
            .map_err(|_| Failed)?
            .error_for_status()
            .map_err(|_| Failed)?;
        let pages = response
            .headers()
            .get("x-pagination-page-count")
            .and_then(|v| v.to_str().ok()?.parse::<usize>().ok());
        let rows: Vec<Value> = response.json().await.map_err(|_| Failed)?;
        let more = q.month.is_none() && pages.map_or(rows.len() == BATCH, |n| page < n);
        let mut items = Vec::new();
        for mut row in rows {
            let item = if q.month.is_some() {
                row[if series { "show" } else { "movie" }].take()
            } else {
                row
            };
            if id(&item).is_none() {
                return Err(Failed);
            }
            if !item["genres"]
                .as_array()
                .is_some_and(|genres| genres.iter().any(|g| g == "anime" || g == "donghua"))
            {
                items.push(item);
            }
        }
        Ok(Batch::Screen(items, more))
    }
}

pub(crate) fn id(item: &Value) -> Option<u64> {
    item["ids"]["trakt"].as_u64()
}

fn number(value: &Value) -> Option<u32> {
    u32::try_from(value.as_u64()?)
        .ok()
        .filter(|value| *value > 0)
}

/// El título de España y, si no, cualquiera en español. Trakt lo deja vacío cuando coincide
/// con el original, y en una obra española el original ya es el bueno.
fn title(item: &Value, translated: Option<String>) -> String {
    translated
        .or_else(|| {
            (item["language"] == "es")
                .then(|| text(&item["original_title"]))
                .flatten()
        })
        .or_else(|| text(&item["title"]))
        .unwrap_or_else(|| "Sin título".into())
}

fn parse_translation(body: &Value) -> Translation {
    let rows = body.as_array().map(Vec::as_slice).unwrap_or_default();
    let pick = |field: &str| {
        let (spain, others): (Vec<_>, Vec<_>) = rows.iter().partition(|row| row["country"] == "es");
        // Una fila de España sin título dice que allí se llama como el original.
        if field == "title" && !spain.is_empty() {
            return spain.iter().find_map(|row| text(&row[field]));
        }
        spain
            .into_iter()
            .chain(others)
            .find_map(|row| text(&row[field]))
    };
    Translation {
        title: pick("title"),
        synopsis: pick("overview"),
    }
}

/// `science-fiction` pasa a `Sci-Fi`, como en AniList; el resto, a palabras con mayúscula.
fn genres(item: &Value) -> Vec<String> {
    let slugs = item["genres"].as_array().into_iter().flatten();
    slugs
        .filter_map(Value::as_str)
        .map(|slug| match slug {
            "science-fiction" => "Sci-Fi".into(),
            _ => slug
                .split('-')
                .map(|word| {
                    let mut letters = word.chars();
                    letters.next().map_or_else(String::new, |first| {
                        first.to_uppercase().chain(letters).collect()
                    })
                })
                .collect::<Vec<_>>()
                .join(" "),
        })
        .collect()
}

fn airing(kind: WorkKind, item: &Value) -> Option<Airing> {
    match (kind, item["status"].as_str()?) {
        (_, "ended" | "released") => Some(Airing::Finished),
        (_, "canceled") => Some(Airing::Cancelled),
        (_, "returning series" | "continuing") => Some(Airing::Releasing),
        (_, "in production" | "planned" | "upcoming" | "pilot" | "post production" | "rumored") => {
            Some(Airing::Upcoming)
        }
        _ => None,
    }
}

/// Una película no tiene más que ver; una serie, mientras Trakt no diga que ha terminado, sí.
fn release_status(kind: WorkKind, item: &Value) -> ReleaseStatus {
    match (kind, airing(kind, item)) {
        (WorkKind::Movie, _) | (_, Some(Airing::Finished | Airing::Cancelled)) => {
            ReleaseStatus::Finished
        }
        _ => ReleaseStatus::Ongoing,
    }
}

/// Sin la temporada 0, que son los especiales y no cuentan para el total. `None` si la
/// respuesta no se sostiene: Trakt da una lista, vacía si no hay temporadas, y guardar otra
/// cosa como «sin temporadas» borraría las que ya se conocen.
fn parse_seasons(body: &Value, now: DateTime<Utc>) -> Option<Vec<WorkSeason>> {
    let body = body.as_array()?;
    if body
        .iter()
        .any(|season| season["episode_count"].as_u64() > Some(MAX_SEASON_EPISODES))
    {
        return None;
    }
    let mut seasons: Vec<_> = body
        .iter()
        .filter_map(|season| {
            let number = number(&season["number"])?;
            let listed = season["episodes"].as_array().map(Vec::as_slice);
            let listed = listed.unwrap_or_default();
            let announced = season["episode_count"].as_u64().unwrap_or(0) as usize;
            let aired = season["aired_episodes"].as_u64().unwrap_or(0);
            let episodes = announced.max(listed.len());
            let mut pending: Vec<_> = listed
                .iter()
                .filter_map(|episode| {
                    let airs_at = episode["first_aired"]
                        .as_str()
                        .and_then(|date| date.parse::<DateTime<Utc>>().ok());
                    match airs_at {
                        Some(date) => (date > now).then_some(Some(date)),
                        // Sin fecha: emitido si entra en los que Trakt cuenta como tales.
                        None => (episode["number"].as_u64()? > aired).then_some(None),
                    }
                })
                .collect();
            // Anunciados de los que aún no hay ni ficha.
            pending.extend(std::iter::repeat_n(None, episodes - listed.len()));
            if listed.is_empty() {
                pending.truncate(episodes.saturating_sub(aired as usize));
            }
            Some(WorkSeason {
                number,
                episodes: episodes.try_into().ok()?,
                pending,
            })
        })
        .collect();
    seasons.sort_by_key(|season| season.number);
    Some(seasons)
}

fn cast(people: &Value) -> Vec<Person> {
    let cast = people["cast"].as_array().into_iter().flatten();
    cast.filter_map(|row| {
        Some(Person {
            name: text(&row["person"]["name"])?,
            role: row["characters"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(text)
                .collect::<Vec<_>>()
                .join(", "),
        })
    })
    .take(MAX_CAST)
    .collect()
}

fn directors(people: &Value) -> Vec<String> {
    let crew = people["crew"]["directing"].as_array().into_iter().flatten();
    crew.filter(|row| {
        let jobs = row["jobs"].as_array().into_iter().flatten();
        jobs.into_iter().any(|job| job == "Director")
    })
    .filter_map(|row| text(&row["person"]["name"]))
    .take(3)
    .collect()
}

impl From<EntryType> for WorkKind {
    fn from(kind: EntryType) -> Self {
        match kind {
            EntryType::Anime => Self::Anime,
            EntryType::Manga => Self::Manga,
            EntryType::Game => Self::Game,
            EntryType::Series => Self::Series,
            EntryType::Movie => Self::Movie,
        }
    }
}

#[cfg(test)]
#[path = "trakt_client_tests.rs"]
mod tests;
