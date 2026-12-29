//! Consultas de descubrimiento a AniList (temporada, manga) e IGDB (juegos esperados).

use std::time::Duration;

use chrono::{DateTime, Datelike, NaiveDate, SecondsFormat};
use reqwest::{Client, RequestBuilder, StatusCode, header};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;

use crate::{
    catalog_clients::IgdbClient,
    discover_cache::LoadError,
    error::ApiError,
    season::{AnimeSeason, DateRange, Season, madrid_date},
};

const ANIME_FIELDS: &str = "id title { english romaji } coverImage { large color } averageScore \
popularity episodes studios(isMain: true) { nodes { name } } genres season seasonYear status \
nextAiringEpisode { episode airingAt }";
const MANGA_FIELDS: &str = "id title { english romaji } coverImage { large color } averageScore genres chapters startDate { year }";
const IGDB_FIELDS: &str = "fields name,slug,first_release_date,hypes,platforms.abbreviation,\
platforms.name,genres.name,cover.image_id;";
const IGDB_COVER: &str = "https://images.igdb.com/igdb/image/upload/t_cover_big";

#[derive(utoipa::ToSchema, Clone, Debug, PartialEq, Serialize)]
#[schema(as = DiscoverNextEpisode)]
pub(crate) struct NextEpisode {
    pub(crate) number: i64,
    #[schema(format = DateTime)]
    pub(crate) airing_at: String,
}

#[derive(utoipa::ToSchema, Clone, Debug, PartialEq, Serialize)]
#[schema(as = DiscoverAnimeItem)]
pub(crate) struct AnimeItem {
    pub(crate) id: i64,
    pub(crate) title: String,
    #[schema(required)]
    pub(crate) title_english: Option<String>,
    #[schema(required)]
    pub(crate) title_romaji: Option<String>,
    #[schema(required)]
    pub(crate) cover_url: Option<String>,
    #[schema(required)]
    pub(crate) cover_color: Option<String>,
    #[schema(required)]
    pub(crate) score: Option<f64>,
    pub(crate) popularity: i64,
    #[schema(required)]
    pub(crate) episodes: Option<i64>,
    #[schema(required)]
    pub(crate) studio: Option<String>,
    pub(crate) genres: Vec<String>,
    #[schema(required)]
    pub(crate) season: Option<Season>,
    #[schema(required)]
    pub(crate) season_year: Option<i32>,
    #[schema(required)]
    pub(crate) status: Option<String>,
    #[schema(required)]
    pub(crate) next_episode: Option<NextEpisode>,
}

#[derive(utoipa::ToSchema, Clone, Debug, PartialEq, Serialize)]
#[schema(as = DiscoverMangaItem)]
pub(crate) struct MangaItem {
    pub(crate) id: i64,
    pub(crate) title: String,
    #[schema(required)]
    pub(crate) title_english: Option<String>,
    #[schema(required)]
    pub(crate) title_romaji: Option<String>,
    #[schema(required)]
    pub(crate) cover_url: Option<String>,
    #[schema(required)]
    pub(crate) cover_color: Option<String>,
    #[schema(required)]
    pub(crate) score: Option<f64>,
    pub(crate) genres: Vec<String>,
    #[schema(required)]
    pub(crate) chapters: Option<i64>,
    #[schema(required)]
    pub(crate) year: Option<i32>,
}

#[derive(utoipa::ToSchema, Clone, Debug, PartialEq, Serialize)]
#[schema(as = DiscoverGameItem)]
pub(crate) struct GameItem {
    pub(crate) id: i64,
    pub(crate) title: String,
    #[schema(required)]
    pub(crate) slug: Option<String>,
    #[schema(required)]
    pub(crate) cover_url: Option<String>,
    #[schema(required)]
    pub(crate) release_date: Option<NaiveDate>,
    #[schema(required)]
    pub(crate) year: Option<i32>,
    pub(crate) platforms: Vec<String>,
    pub(crate) hypes: i64,
    pub(crate) genres: Vec<String>,
}

/// Listas de AniList de una temporada, tal como se guardan en la caché.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SeasonLists {
    pub(crate) season: AnimeSeason,
    /// `pageInfo.total` de la lista de populares.
    pub(crate) total: i64,
    /// Hasta 50, por popularidad descendente.
    pub(crate) popular: Vec<AnimeItem>,
    /// Hasta 10 por nota descendente (`popularity_greater: 5000`); vacía si no se pidió.
    pub(crate) top_rated: Vec<AnimeItem>,
}

/// Lista de «Lo que más se lee».
#[derive(utoipa::ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[schema(rename_all = "lowercase")]
pub(crate) enum MangaList {
    Trending,
    New,
}

impl MangaList {
    pub(crate) fn parse(raw: Option<&str>) -> Result<Self, ApiError> {
        match raw {
            None | Some("trending") => Ok(Self::Trending),
            Some("new") => Ok(Self::New),
            Some(_) => Err(ApiError::Invalid(
                "Input should be 'trending' or 'new'".into(),
            )),
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Trending => "trending",
            Self::New => "new",
        }
    }
}

pub(crate) struct DiscoverSources {
    http: Client,
    anilist_url: String,
    igdb: IgdbClient,
    timeout: Duration,
}

impl DiscoverSources {
    pub(crate) fn new(anilist_url: String, igdb: IgdbClient, timeout: Duration) -> Self {
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .unwrap_or_default();
        Self {
            http,
            anilist_url,
            igdb,
            timeout,
        }
    }

    pub(crate) fn igdb_configured(&self) -> bool {
        self.igdb.has_credentials()
    }

    /// Populares de la temporada y, si `with_top_rated`, las mejor valoradas, en una sola petición.
    pub(crate) async fn anime_season(
        &self,
        season: AnimeSeason,
        with_top_rated: bool,
    ) -> Result<SeasonLists, LoadError> {
        let filter = "type: ANIME, isAdult: false, season: $season, seasonYear: $seasonYear";
        let mut query = format!(
            "query ($season: MediaSeason, $seasonYear: Int) {{ popular: Page(page: 1, perPage: 50) \
             {{ pageInfo {{ total }} media({filter}, sort: POPULARITY_DESC) {{ {ANIME_FIELDS} }} }}"
        );
        if with_top_rated {
            query.push_str(&format!(
                " topRated: Page(page: 1, perPage: 10) {{ media({filter}, sort: SCORE_DESC, \
                 popularity_greater: 5000) {{ {ANIME_FIELDS} }} }}"
            ));
        }
        query.push_str(" }");
        let variables = json!({"season": season.season.anilist(), "seasonYear": season.year});
        let data: SeasonData = self.anilist(&query, variables).await?;
        let total = data.popular.page_info.and_then(|info| info.total);
        let popular: Vec<AnimeItem> = media(data.popular.media).map(RawMedia::anime).collect();
        let top_rated = data.top_rated.map_or_else(Vec::new, |page| {
            media(page.media).map(RawMedia::anime).collect()
        });
        Ok(SeasonLists {
            season,
            total: total.unwrap_or(popular.len() as i64),
            popular,
            top_rated,
        })
    }

    pub(crate) async fn manga(
        &self,
        list: MangaList,
        started_after: NaiveDate,
    ) -> Result<Vec<MangaItem>, LoadError> {
        let filter = "type: MANGA, isAdult: false, format_in: [MANGA, ONE_SHOT]";
        let (query, variables) = match list {
            MangaList::Trending => (
                format!(
                    "query {{ Page(page: 1, perPage: 12) {{ media({filter}, sort: TRENDING_DESC) \
                     {{ {MANGA_FIELDS} }} }} }}"
                ),
                json!({}),
            ),
            MangaList::New => (
                format!(
                    "query ($startedAfter: FuzzyDateInt) {{ Page(page: 1, perPage: 12) {{ \
                     media({filter}, sort: POPULARITY_DESC, startDate_greater: $startedAfter) \
                     {{ {MANGA_FIELDS} }} }} }}"
                ),
                json!({"startedAfter": fuzzy_date(started_after)}),
            ),
        };
        let data: MangaData = self.anilist(&query, variables).await?;
        Ok(media(data.page.media).map(RawMedia::manga).collect())
    }

    pub(crate) async fn games(&self, range: DateRange) -> Result<Vec<GameItem>, LoadError> {
        if !self.igdb.has_credentials() {
            return Err(LoadError::Failed);
        }
        let Some(token) = self.igdb.get_token(&self.http).await else {
            eprintln!("Fallo de descubrimiento: token de Twitch para IGDB");
            return Err(LoadError::Failed);
        };
        let (from, to) = range.timestamps();
        let body = format!(
            "{IGDB_FIELDS} where first_release_date >= {from} & first_release_date < {to} \
             & hypes > 0 & version_parent = null; sort hypes desc; limit 6;"
        );
        let request = self
            .http
            .post(&self.igdb.games_url)
            .header("Client-ID", &self.igdb.client_id)
            .bearer_auth(token)
            .header(header::ACCEPT, "application/json")
            .body(body);
        let games: Vec<RawGame> = self.send("IGDB", request).await?;
        let mut items: Vec<GameItem> = games.into_iter().map(RawGame::item).collect();
        // Apicalypse admite un solo criterio de orden; el desempate por fecha se hace aquí.
        items.sort_by_key(|item| (std::cmp::Reverse(item.hypes), item.release_date));
        Ok(items)
    }

    async fn anilist<T: DeserializeOwned>(
        &self,
        query: &str,
        variables: serde_json::Value,
    ) -> Result<T, LoadError> {
        let request = self
            .http
            .post(&self.anilist_url)
            .header(header::ACCEPT, "application/json")
            .json(&json!({"query": query, "variables": variables}));
        let body: GraphQl<T> = self.send("AniList", request).await?;
        // Una respuesta con `errors` y sin `data` es un fallo, no una lista vacía.
        body.data.ok_or_else(|| {
            eprintln!("Fallo de descubrimiento en AniList: respuesta sin datos");
            LoadError::Failed
        })
    }

    async fn send<T: DeserializeOwned>(
        &self,
        provider: &str,
        request: RequestBuilder,
    ) -> Result<T, LoadError> {
        let response = request
            .timeout(self.timeout)
            .send()
            .await
            .map_err(|error| {
                eprintln!(
                    "Fallo de descubrimiento en {provider}: {}",
                    error.without_url()
                );
                LoadError::Failed
            })?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::TOO_MANY_REQUESTS => {
                eprintln!("Fallo de descubrimiento en {provider}: límite de peticiones");
                return Err(LoadError::RateLimited(retry_after(response.headers())));
            }
            status => {
                eprintln!("Fallo de descubrimiento en {provider}: estado {status}");
                return Err(LoadError::Failed);
            }
        }
        let bytes = response.bytes().await.map_err(|_| LoadError::Failed)?;
        serde_json::from_slice(&bytes).map_err(|error| {
            eprintln!("Fallo de descubrimiento en {provider}: respuesta inválida ({error})");
            LoadError::Failed
        })
    }
}

fn retry_after(headers: &header::HeaderMap) -> Option<Duration> {
    let seconds = headers.get(header::RETRY_AFTER)?.to_str().ok()?.trim();
    seconds.parse().ok().map(Duration::from_secs)
}

/// `FuzzyDateInt` de AniList: `YYYYMMDD`.
fn fuzzy_date(date: NaiveDate) -> i64 {
    i64::from(date.year()) * 10_000 + i64::from(date.month()) * 100 + i64::from(date.day())
}

fn media(items: Option<Vec<Option<RawMedia>>>) -> impl Iterator<Item = RawMedia> {
    items.into_iter().flatten().flatten()
}

fn names(items: Option<Vec<Option<String>>>) -> Vec<String> {
    items.into_iter().flatten().flatten().collect()
}

#[derive(Deserialize)]
struct GraphQl<T> {
    data: Option<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SeasonData {
    popular: RawPage,
    top_rated: Option<RawPage>,
}

#[derive(Deserialize)]
struct MangaData {
    #[serde(rename = "Page")]
    page: RawPage,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawPage {
    page_info: Option<RawPageInfo>,
    media: Option<Vec<Option<RawMedia>>>,
}

#[derive(Deserialize)]
struct RawPageInfo {
    total: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMedia {
    id: i64,
    title: Option<RawTitle>,
    cover_image: Option<RawCover>,
    average_score: Option<f64>,
    popularity: Option<i64>,
    episodes: Option<i64>,
    chapters: Option<i64>,
    studios: Option<RawStudios>,
    genres: Option<Vec<Option<String>>>,
    season: Option<String>,
    season_year: Option<i32>,
    status: Option<String>,
    next_airing_episode: Option<RawAiring>,
    start_date: Option<RawDate>,
}

#[derive(Deserialize)]
struct RawTitle {
    english: Option<String>,
    romaji: Option<String>,
}

#[derive(Deserialize)]
struct RawCover {
    large: Option<String>,
    color: Option<String>,
}

#[derive(Deserialize)]
struct RawStudios {
    nodes: Option<Vec<Option<RawName>>>,
}

#[derive(Deserialize)]
struct RawName {
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAiring {
    episode: i64,
    airing_at: i64,
}

#[derive(Deserialize)]
struct RawDate {
    year: Option<i32>,
}

/// Campos comunes a anime y manga.
struct Common {
    title: String,
    title_english: Option<String>,
    title_romaji: Option<String>,
    cover_url: Option<String>,
    cover_color: Option<String>,
    score: Option<f64>,
}

impl RawMedia {
    fn common(&mut self) -> Common {
        let (english, romaji) = self
            .title
            .take()
            .map_or((None, None), |title| (title.english, title.romaji));
        // Mismo criterio que la búsqueda de catálogo: inglés si existe, si no romaji.
        let title = [&english, &romaji]
            .into_iter()
            .flatten()
            .find(|title| !title.is_empty())
            .cloned()
            .unwrap_or_else(|| "Sin título".into());
        let (cover_url, cover_color) = self
            .cover_image
            .take()
            .map_or((None, None), |cover| (cover.large, cover.color));
        Common {
            title,
            title_english: english,
            title_romaji: romaji,
            cover_url,
            cover_color,
            score: self.average_score.map(|score| score.round() / 10.0),
        }
    }

    fn anime(mut self) -> AnimeItem {
        let common = self.common();
        let studio = self
            .studios
            .and_then(|studios| studios.nodes)
            .into_iter()
            .flatten()
            .flatten()
            .find_map(|studio| studio.name);
        let next_episode = self.next_airing_episode.and_then(|airing| {
            Some(NextEpisode {
                number: airing.episode,
                airing_at: DateTime::from_timestamp(airing.airing_at, 0)?
                    .to_rfc3339_opts(SecondsFormat::Secs, true),
            })
        });
        AnimeItem {
            id: self.id,
            title: common.title,
            title_english: common.title_english,
            title_romaji: common.title_romaji,
            cover_url: common.cover_url,
            cover_color: common.cover_color,
            score: common.score,
            popularity: self.popularity.unwrap_or(0),
            episodes: self.episodes,
            studio,
            genres: names(self.genres),
            season: self.season.as_deref().and_then(Season::from_anilist),
            season_year: self.season_year,
            status: self.status,
            next_episode,
        }
    }

    fn manga(mut self) -> MangaItem {
        let common = self.common();
        MangaItem {
            id: self.id,
            title: common.title,
            title_english: common.title_english,
            title_romaji: common.title_romaji,
            cover_url: common.cover_url,
            cover_color: common.cover_color,
            score: common.score,
            genres: names(self.genres),
            chapters: self.chapters,
            year: self.start_date.and_then(|date| date.year),
        }
    }
}

#[derive(Deserialize)]
struct RawGame {
    id: i64,
    name: Option<String>,
    slug: Option<String>,
    first_release_date: Option<i64>,
    hypes: Option<i64>,
    platforms: Option<Vec<RawPlatform>>,
    genres: Option<Vec<RawName>>,
    cover: Option<RawGameCover>,
}

#[derive(Deserialize)]
struct RawPlatform {
    abbreviation: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize)]
struct RawGameCover {
    image_id: Option<String>,
}

impl RawGame {
    fn item(self) -> GameItem {
        let released = self
            .first_release_date
            .and_then(|seconds| DateTime::from_timestamp(seconds, 0))
            .map(madrid_date);
        let platforms = self
            .platforms
            .into_iter()
            .flatten()
            .filter_map(|platform| {
                platform
                    .abbreviation
                    .filter(|name| !name.is_empty())
                    .or(platform.name.filter(|name| !name.is_empty()))
            })
            .collect();
        GameItem {
            id: self.id,
            title: self
                .name
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "Sin título".into()),
            slug: self.slug,
            cover_url: self
                .cover
                .and_then(|cover| cover.image_id)
                .filter(|id| !id.is_empty())
                .map(|id| format!("{IGDB_COVER}/{id}.jpg")),
            release_date: released,
            year: released.map(|date| date.year()),
            platforms,
            hypes: self.hypes.unwrap_or(0),
            genres: self
                .genres
                .into_iter()
                .flatten()
                .filter_map(|genre| genre.name)
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::discover_fixtures::{FakeOrigin, Reply, anime, anime_page, manga};

    fn sources(origin: &FakeOrigin) -> DiscoverSources {
        let igdb = IgdbClient::new(
            &origin.url,
            format!("{}/token", origin.url),
            "client-id".into(),
            "client-secret".into(),
        );
        DiscoverSources::new(origin.url.clone(), igdb, Duration::from_secs(2))
    }

    fn fall_2026() -> AnimeSeason {
        AnimeSeason {
            season: Season::Fall,
            year: 2026,
        }
    }

    fn sent(origin: &FakeOrigin) -> Value {
        serde_json::from_str(origin.bodies().last().unwrap()).unwrap()
    }

    #[tokio::test]
    async fn anime_season_query_asks_for_popular_and_top_rated_of_the_season() {
        let origin = FakeOrigin::start(Reply::Json(anime_page(0, vec![], Some(vec![])))).await;
        sources(&origin)
            .anime_season(fall_2026(), true)
            .await
            .unwrap();
        let body = sent(&origin);
        assert_eq!(
            body["variables"],
            json!({"season": "FALL", "seasonYear": 2026})
        );
        let query = body["query"].as_str().unwrap();
        for fragment in [
            "popular: Page(page: 1, perPage: 50)",
            "pageInfo { total }",
            "type: ANIME",
            "isAdult: false",
            "season: $season",
            "seasonYear: $seasonYear",
            "sort: POPULARITY_DESC",
            "topRated: Page(page: 1, perPage: 10)",
            "sort: SCORE_DESC",
            "popularity_greater: 5000",
            "studios(isMain: true)",
            "nextAiringEpisode { episode airingAt }",
        ] {
            assert!(query.contains(fragment), "{fragment}");
        }
        assert_eq!(origin.count(), 1);
    }

    #[tokio::test]
    async fn next_season_query_skips_top_rated() {
        let origin = FakeOrigin::start(Reply::Json(anime_page(0, vec![], None))).await;
        let winter = fall_2026().next();
        let lists = sources(&origin).anime_season(winter, false).await.unwrap();
        let body = sent(&origin);
        assert_eq!(
            body["variables"],
            json!({"season": "WINTER", "seasonYear": 2027})
        );
        assert!(!body["query"].as_str().unwrap().contains("SCORE_DESC"));
        assert_eq!(lists.season, winter);
        assert!(lists.top_rated.is_empty());
    }

    #[tokio::test]
    async fn maps_anime_items() {
        let mut sparse = json!({"id": 2, "title": {"english": null, "romaji": "Kusuriya"}});
        let untitled = json!({"id": 3, "title": {"english": "", "romaji": null}, "genres": null,
            "studios": {"nodes": []}, "season": "UNKNOWN", "nextAiringEpisode": null});
        sparse["averageScore"] = json!(null);
        let page = anime_page(
            120,
            vec![
                anime(1, "Frieren", 900, Some(82), &["Adventure"]),
                sparse,
                untitled,
            ],
            Some(vec![]),
        );
        let origin = FakeOrigin::start(Reply::Json(page)).await;
        let lists = sources(&origin)
            .anime_season(fall_2026(), true)
            .await
            .unwrap();
        assert_eq!(lists.total, 120);
        assert_eq!(
            lists.popular[0],
            AnimeItem {
                id: 1,
                title: "Frieren".into(),
                title_english: Some("Frieren".into()),
                title_romaji: Some("Frieren (romaji)".into()),
                cover_url: Some("https://img.example/1.jpg".into()),
                cover_color: Some("#e4a15d".into()),
                score: Some(8.2),
                popularity: 900,
                episodes: Some(12),
                studio: Some("Madhouse".into()),
                genres: vec!["Adventure".into()],
                season: Some(Season::Fall),
                season_year: Some(2026),
                status: Some("RELEASING".into()),
                next_episode: Some(NextEpisode {
                    number: 12,
                    airing_at: "2026-12-18T14:00:00Z".into(),
                }),
            }
        );
        let sparse = &lists.popular[1];
        assert_eq!(sparse.title, "Kusuriya");
        assert_eq!(sparse.title_english, None);
        assert_eq!(sparse.score, None);
        assert_eq!(sparse.popularity, 0);
        assert_eq!(sparse.cover_url, None);
        assert_eq!(sparse.studio, None);
        assert!(sparse.genres.is_empty());
        let untitled = &lists.popular[2];
        assert_eq!(untitled.title, "Sin título");
        assert_eq!(untitled.season, None);
        assert_eq!(untitled.next_episode, None);
        assert_eq!(
            serde_json::to_value(untitled).unwrap()["season"],
            Value::Null
        );
    }

    #[tokio::test]
    async fn anime_failures_are_reported_as_load_errors() {
        let origin = FakeOrigin::start(Reply::Status(500, None)).await;
        let sources = sources(&origin);
        assert_eq!(
            sources.anime_season(fall_2026(), true).await,
            Err(LoadError::Failed)
        );
        origin.set(Reply::Status(429, Some("120")));
        assert_eq!(
            sources.anime_season(fall_2026(), true).await,
            Err(LoadError::RateLimited(Some(Duration::from_secs(120))))
        );
        origin.set(Reply::Status(429, None));
        assert_eq!(
            sources.anime_season(fall_2026(), true).await,
            Err(LoadError::RateLimited(None))
        );
        for body in [
            json!({"errors": [{"message": "Too complex"}]}),
            json!({"errors": [{"message": "Too complex"}], "data": null}),
            json!({"data": {"popular": null}}),
            json!("no es un objeto"),
        ] {
            origin.set(Reply::Json(body.clone()));
            assert_eq!(
                sources.anime_season(fall_2026(), true).await,
                Err(LoadError::Failed),
                "{body}"
            );
        }
    }

    #[tokio::test]
    async fn manga_queries_use_the_list_sort_and_filters() {
        let page = json!({"data": {"Page": {"media": [manga(7, "Dandadan")]}}});
        let origin = FakeOrigin::start(Reply::Json(page)).await;
        let sources = sources(&origin);
        let after: NaiveDate = "2026-08-31".parse().unwrap();

        let trending = sources.manga(MangaList::Trending, after).await.unwrap();
        let body = sent(&origin);
        let query = body["query"].as_str().unwrap();
        assert!(query.contains("sort: TRENDING_DESC"));
        assert!(!query.contains("startDate_greater"));

        sources.manga(MangaList::New, after).await.unwrap();
        let new = sent(&origin);
        let new_query = new["query"].as_str().unwrap();
        assert!(new_query.contains("sort: POPULARITY_DESC"));
        assert!(new_query.contains("startDate_greater: $startedAfter"));
        assert_eq!(new["variables"], json!({"startedAfter": 20_260_831}));

        for query in [query, new_query] {
            for fragment in [
                "Page(page: 1, perPage: 12)",
                "type: MANGA",
                "isAdult: false",
                "format_in: [MANGA, ONE_SHOT]",
            ] {
                assert!(query.contains(fragment), "{fragment}");
            }
        }
        assert_eq!(
            trending,
            vec![MangaItem {
                id: 7,
                title: "Dandadan".into(),
                title_english: Some("Dandadan".into()),
                title_romaji: Some("Romaji".into()),
                cover_url: Some("https://img.example/m.jpg".into()),
                cover_color: None,
                score: Some(8.5),
                genres: vec!["Drama".into()],
                chapters: Some(120),
                year: Some(2026),
            }]
        );
    }

    #[tokio::test]
    async fn games_query_filters_the_madrid_window_and_maps_items() {
        let games = json!([
            {"id": 1, "name": "Ember & Iron", "slug": "ember-and-iron",
             "first_release_date": 1_796_340_600, "hypes": 18_400,
             "platforms": [{"abbreviation": "PS5", "name": "PlayStation 5"}, {"name": "PC (Microsoft Windows)"}],
             "genres": [{"name": "Role-playing (RPG)"}], "cover": {"image_id": "abc"}},
            {"id": 2, "name": "Later tie", "first_release_date": 1_797_000_000, "hypes": 500},
            {"id": 3, "name": "Earlier tie", "first_release_date": 1_796_500_000, "hypes": 500,
             "platforms": [{}]}
        ]);
        let origin = FakeOrigin::start(Reply::Json(games)).await;
        let now = "2026-12-17T10:00:00Z".parse().unwrap();
        let range = DateRange::for_window(crate::season::GameWindow::Month, now);
        let items = sources(&origin).games(range).await.unwrap();

        assert_eq!(origin.paths(), ["/token", "/games"]);
        let body = origin.bodies().pop().unwrap();
        assert!(body.starts_with(IGDB_FIELDS), "{body}");
        assert!(body.contains(
            "where first_release_date >= 1796079600 & first_release_date < 1798758000 \
             & hypes > 0 & version_parent = null;"
        ));
        assert!(body.contains("sort hypes desc;"));
        assert!(body.contains("limit 6;"));

        assert_eq!(
            items[0],
            GameItem {
                id: 1,
                title: "Ember & Iron".into(),
                slug: Some("ember-and-iron".into()),
                cover_url: Some(format!("{IGDB_COVER}/abc.jpg")),
                release_date: Some("2026-12-04".parse().unwrap()),
                year: Some(2026),
                platforms: vec!["PS5".into(), "PC (Microsoft Windows)".into()],
                hypes: 18_400,
                genres: vec!["Role-playing (RPG)".into()],
            }
        );
        assert_eq!(
            items.iter().map(|item| item.id).collect::<Vec<_>>(),
            [1, 3, 2]
        );
        assert_eq!(items[1].cover_url, None);
        assert!(items[1].platforms.is_empty());
        assert_eq!(
            serde_json::to_value(&items[0]).unwrap()["release_date"],
            json!("2026-12-04")
        );
    }

    #[tokio::test]
    async fn games_failures_are_reported_as_load_errors() {
        let origin = FakeOrigin::start(Reply::Status(503, None)).await;
        let sources = sources(&origin);
        let range = DateRange::for_window(
            crate::season::GameWindow::Quarter,
            "2026-12-17T10:00:00Z".parse().unwrap(),
        );
        assert_eq!(sources.games(range).await, Err(LoadError::Failed));
        origin.set(Reply::Status(429, Some("30")));
        assert_eq!(
            sources.games(range).await,
            Err(LoadError::RateLimited(Some(Duration::from_secs(30))))
        );
        origin.set(Reply::Json(json!({"message": "not a list"})));
        assert_eq!(sources.games(range).await, Err(LoadError::Failed));
    }

    #[test]
    fn parses_manga_list_with_default_and_rejects_others() {
        assert_eq!(MangaList::parse(None).unwrap(), MangaList::Trending);
        assert_eq!(MangaList::parse(Some("new")).unwrap(), MangaList::New);
        assert!(matches!(
            MangaList::parse(Some("popular")),
            Err(ApiError::Invalid(detail)) if detail == "Input should be 'trending' or 'new'"
        ));
    }
}
