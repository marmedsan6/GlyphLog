//! Descubrimiento público: temporada de anime, manga y juegos esperados con caché compartida.
//!
//! La caché de la temporada actual es la misma para `/discover/anime-season?period=current` y
//! para la capa personal: `peek_current_season` nunca llama a AniList y `current_season` la
//! recarga si hace falta, como el endpoint público.

use std::{collections::HashMap, env};

use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use serde::Serialize;

use crate::{
    catalog_clients::IgdbClient,
    discover_cache::{CachePolicy, Cached, Clock, DiscoverCache, Unavailable, system_clock},
    discover_clients::{AnimeItem, DiscoverSources, GameItem, MangaItem, MangaList, SeasonLists},
    error::ApiError,
    season::{AnimeSeason, DateRange, GameWindow, Season, manga_started_after},
};

const SEASON_UNAVAILABLE: &str = "No se pudo cargar la temporada de AniList. Inténtalo más tarde.";
const MANGA_UNAVAILABLE: &str = "No se pudo cargar el manga de AniList. Inténtalo más tarde.";
const GAMES_UNAVAILABLE: &str = "No se pudieron cargar los juegos de IGDB. Inténtalo más tarde.";
const GAMES_NOT_CONFIGURED: &str = "El catálogo de juegos no está configurado";
const GRID_SIZE: usize = 9;
const STATS_SIZE: usize = 8;

/// Temporada que pide `/discover/anime-season`.
#[derive(utoipa::ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[schema(rename_all = "lowercase")]
pub(crate) enum SeasonPeriod {
    Current,
    Next,
}

impl SeasonPeriod {
    pub(crate) fn parse(raw: Option<&str>) -> Result<Self, ApiError> {
        match raw {
            None | Some("current") => Ok(Self::Current),
            Some("next") => Ok(Self::Next),
            Some(_) => Err(ApiError::Invalid(
                "Input should be 'current' or 'next'".into(),
            )),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Next => "next",
        }
    }
}

/// Orígenes y tiempos del descubrimiento; los tests inyectan URLs locales y tiempos cortos.
pub(crate) struct DiscoverConfig {
    pub(crate) anilist_url: String,
    pub(crate) igdb_base_url: String,
    pub(crate) twitch_token_url: String,
    pub(crate) igdb_client_id: String,
    pub(crate) igdb_client_secret: String,
    pub(crate) policy: CachePolicy,
}

impl DiscoverConfig {
    /// Las mismas variables que la búsqueda de catálogo (`external_search.rs`).
    pub(crate) fn from_env() -> Self {
        let setting = |name: &str, default: &str| env::var(name).unwrap_or_else(|_| default.into());
        Self {
            anilist_url: setting("ANILIST_BASE_URL", "https://graphql.anilist.co"),
            igdb_base_url: setting("IGDB_BASE_URL", "https://api.igdb.com/v4"),
            twitch_token_url: setting("TWITCH_TOKEN_URL", "https://id.twitch.tv/oauth2/token"),
            igdb_client_id: setting("IGDB_CLIENT_ID", ""),
            igdb_client_secret: setting("IGDB_CLIENT_SECRET", ""),
            policy: CachePolicy::default(),
        }
    }
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct AnimeSeasonResponse {
    #[schema(value_type = SeasonPeriod)]
    period: &'static str,
    season: Season,
    year: i32,
    total: i64,
    items: Vec<AnimeItem>,
    #[schema(required)]
    stats: Option<SeasonStats>,
    #[schema(format = DateTime)]
    fetched_at: String,
    stale: bool,
}

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = AnimeSeasonStats)]
struct SeasonStats {
    sample_size: usize,
    genres: Vec<GenreCount>,
    top_rated: Vec<AnimeItem>,
}

#[derive(utoipa::ToSchema, Debug, PartialEq, Serialize)]
struct GenreCount {
    name: String,
    count: usize,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct MangaResponse {
    #[schema(value_type = MangaList)]
    list: &'static str,
    items: Vec<MangaItem>,
    #[schema(format = DateTime)]
    fetched_at: String,
    stale: bool,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct GamesResponse {
    #[schema(value_type = GameWindow)]
    window: &'static str,
    from: NaiveDate,
    to: NaiveDate,
    items: Vec<GameItem>,
    #[schema(format = DateTime)]
    fetched_at: String,
    stale: bool,
}

pub(crate) struct DiscoverService {
    sources: DiscoverSources,
    clock: Clock,
    seasons: DiscoverCache<SeasonLists>,
    manga: DiscoverCache<Vec<MangaItem>>,
    games: DiscoverCache<Vec<GameItem>>,
}

impl DiscoverService {
    pub(crate) fn from_env() -> Self {
        Self::new(DiscoverConfig::from_env(), system_clock())
    }

    pub(crate) fn new(config: DiscoverConfig, clock: Clock) -> Self {
        let igdb = IgdbClient::new(
            &config.igdb_base_url,
            config.twitch_token_url,
            config.igdb_client_id,
            config.igdb_client_secret,
        );
        let policy = config.policy;
        Self {
            sources: DiscoverSources::new(config.anilist_url, igdb, policy.budget),
            seasons: DiscoverCache::new(policy, clock.clone()),
            manga: DiscoverCache::new(policy, clock.clone()),
            games: DiscoverCache::new(policy, clock.clone()),
            clock,
        }
    }

    pub(crate) async fn anime_season(
        &self,
        period: SeasonPeriod,
    ) -> Result<AnimeSeasonResponse, ApiError> {
        let current = AnimeSeason::current((self.clock)());
        let cached = match period {
            SeasonPeriod::Current => self.load_season(current, period).await,
            SeasonPeriod::Next => self.load_season(current.next(), period).await,
        }
        .map_err(|Unavailable| ApiError::Unavailable(SEASON_UNAVAILABLE))?;
        let lists = &cached.data;
        let stats = (period == SeasonPeriod::Current).then(|| SeasonStats {
            sample_size: lists.popular.len(),
            genres: genre_counts(&lists.popular),
            top_rated: top_rated(&lists.top_rated),
        });
        Ok(AnimeSeasonResponse {
            period: period.as_str(),
            season: lists.season.season,
            year: lists.season.year,
            total: lists.total,
            items: lists.popular.iter().take(GRID_SIZE).cloned().collect(),
            stats,
            fetched_at: iso_utc(cached.fetched_at),
            stale: cached.stale,
        })
    }

    pub(crate) async fn manga(&self, list: MangaList) -> Result<MangaResponse, ApiError> {
        let started_after = manga_started_after((self.clock)());
        let key = match list {
            MangaList::Trending => "manga:trending".to_owned(),
            MangaList::New => format!("manga:new:{started_after}"),
        };
        let cached = self
            .manga
            .get_or_load(&key, || self.sources.manga(list, started_after))
            .await
            .map_err(|Unavailable| ApiError::Unavailable(MANGA_UNAVAILABLE))?;
        Ok(MangaResponse {
            list: list.as_str(),
            items: cached.data.as_ref().clone(),
            fetched_at: iso_utc(cached.fetched_at),
            stale: cached.stale,
        })
    }

    pub(crate) async fn games(&self, window: GameWindow) -> Result<GamesResponse, ApiError> {
        if !self.sources.igdb_configured() {
            return Err(ApiError::Unavailable(GAMES_NOT_CONFIGURED));
        }
        let range = DateRange::for_window(window, (self.clock)());
        let key = format!("games:{}:{}", window.as_str(), range.from);
        let cached = self
            .games
            .get_or_load(&key, || self.sources.games(range))
            .await
            .map_err(|Unavailable| ApiError::Unavailable(GAMES_UNAVAILABLE))?;
        Ok(GamesResponse {
            window: window.as_str(),
            from: range.from,
            to: range.to,
            items: cached.data.as_ref().clone(),
            fetched_at: iso_utc(cached.fetched_at),
            stale: cached.stale,
        })
    }

    /// Listas de la temporada actual que ya estén en caché (frescas o `stale`, hasta 24 h).
    /// Nunca llama a AniList ni espera a una recarga en curso.
    pub(crate) fn peek_current_season(&self) -> Option<Cached<SeasonLists>> {
        let current = AnimeSeason::current((self.clock)());
        self.seasons
            .peek(&season_key(current, SeasonPeriod::Current))
    }

    /// Listas de la temporada actual, recargándolas como el endpoint público si hace falta.
    pub(crate) async fn current_season(&self) -> Result<Cached<SeasonLists>, Unavailable> {
        let current = AnimeSeason::current((self.clock)());
        self.load_season(current, SeasonPeriod::Current).await
    }

    async fn load_season(
        &self,
        season: AnimeSeason,
        period: SeasonPeriod,
    ) -> Result<Cached<SeasonLists>, Unavailable> {
        let with_top_rated = period == SeasonPeriod::Current;
        self.seasons
            .get_or_load(&season_key(season, period), || {
                self.sources.anime_season(season, with_top_rated)
            })
            .await
    }
}

fn season_key(season: AnimeSeason, period: SeasonPeriod) -> String {
    format!(
        "anime-season:{}:{}-{}",
        period.as_str(),
        season.season.as_str(),
        season.year
    )
}

/// Cuántas series tienen cada género; cuenta desc., nombre asc., como mucho 8.
fn genre_counts(items: &[AnimeItem]) -> Vec<GenreCount> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for item in items {
        let mut genres: Vec<&str> = item.genres.iter().map(String::as_str).collect();
        genres.sort_unstable();
        genres.dedup();
        for genre in genres {
            *counts.entry(genre).or_default() += 1;
        }
    }
    let mut counts: Vec<GenreCount> = counts
        .into_iter()
        .map(|(name, count)| GenreCount {
            name: name.to_owned(),
            count,
        })
        .collect();
    counts.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    counts.truncate(STATS_SIZE);
    counts
}

/// Las 8 primeras con nota, por nota descendente (a igualdad, el orden de AniList).
fn top_rated(items: &[AnimeItem]) -> Vec<AnimeItem> {
    let mut rated: Vec<AnimeItem> = items
        .iter()
        .filter(|item| item.score.is_some())
        .cloned()
        .collect();
    rated.sort_by(|a, b| b.score.unwrap_or(0.0).total_cmp(&a.score.unwrap_or(0.0)));
    rated.truncate(STATS_SIZE);
    rated
}

/// Fecha ISO 8601 en UTC con segundos, como `fetched_at`.
pub(crate) fn iso_utc(instant: DateTime<Utc>) -> String {
    instant.to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{Arc, Mutex},
        time::Duration,
    };

    use chrono::TimeDelta;
    use futures_util::future::join_all;
    use serde_json::{Value, json};

    use super::*;
    use crate::discover_fixtures::{FakeOrigin, Reply, anime, anime_page, manga};

    struct Harness {
        service: DiscoverService,
        origin: FakeOrigin,
        now: Arc<Mutex<DateTime<Utc>>>,
    }

    impl Harness {
        async fn start(reply: Reply) -> Self {
            Self::with(reply, CachePolicy::default(), "client-id").await
        }

        async fn with(reply: Reply, policy: CachePolicy, igdb_client_id: &str) -> Self {
            let origin = FakeOrigin::start(reply).await;
            let now = Arc::new(Mutex::new("2026-12-17T10:00:00Z".parse().unwrap()));
            let shared = now.clone();
            let config = DiscoverConfig {
                anilist_url: origin.url.clone(),
                igdb_base_url: origin.url.clone(),
                twitch_token_url: format!("{}/token", origin.url),
                igdb_client_id: igdb_client_id.into(),
                igdb_client_secret: "secret".into(),
                policy,
            };
            let service = DiscoverService::new(config, Arc::new(move || *shared.lock().unwrap()));
            Self {
                service,
                origin,
                now,
            }
        }

        fn advance(&self, seconds: i64) {
            *self.now.lock().unwrap() += TimeDelta::seconds(seconds);
        }

        async fn season(&self, period: SeasonPeriod) -> Result<Value, ApiError> {
            let response = self.service.anime_season(period).await?;
            Ok(serde_json::to_value(response).unwrap())
        }
    }

    fn popular_page() -> Value {
        let genres: [&[&str]; 11] = [
            &["Action", "Drama"],
            &["Action", "Comedy"],
            &["Romance", "Drama"],
            &["Action"],
            &["Comedy"],
            &["Fantasy"],
            &["Mystery"],
            &["Horror"],
            &["Sports"],
            &["Music"],
            &["Mecha", "Action"],
        ];
        let popular = genres
            .iter()
            .enumerate()
            .map(|(index, genres)| {
                let id = index as i64 + 1;
                anime(
                    id,
                    &format!("Serie {id}"),
                    1000 - id * 10,
                    Some(70 + id),
                    genres,
                )
            })
            .collect();
        let top_rated = vec![
            anime(20, "Buena", 6000, Some(85), &["Drama"]),
            anime(21, "Sin nota", 7000, None, &["Drama"]),
            anime(22, "Mejor", 9000, Some(91), &["Drama"]),
        ];
        anime_page(11, popular, Some(top_rated))
    }

    fn ids(items: &Value) -> Vec<i64> {
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_i64().unwrap())
            .collect()
    }

    #[tokio::test]
    async fn current_season_response_has_grid_and_stats() {
        let harness = Harness::start(Reply::Json(popular_page())).await;
        let body = harness.season(SeasonPeriod::Current).await.unwrap();
        assert_eq!(body["period"], "current");
        assert_eq!(body["season"], "fall");
        assert_eq!(body["year"], 2026);
        assert_eq!(body["total"], 11);
        assert_eq!(ids(&body["items"]), (1..=9).collect::<Vec<_>>());
        assert_eq!(body["items"][0]["score"], json!(7.1));
        assert_eq!(body["stats"]["sample_size"], 11);
        assert_eq!(
            body["stats"]["genres"],
            json!([
                {"name": "Action", "count": 4},
                {"name": "Comedy", "count": 2},
                {"name": "Drama", "count": 2},
                {"name": "Fantasy", "count": 1},
                {"name": "Horror", "count": 1},
                {"name": "Mecha", "count": 1},
                {"name": "Music", "count": 1},
                {"name": "Mystery", "count": 1}
            ])
        );
        assert_eq!(ids(&body["stats"]["top_rated"]), [22, 20]);
        assert_eq!(body["fetched_at"], "2026-12-17T10:00:00Z");
        assert_eq!(body["stale"], false);
        let sent: Value = serde_json::from_str(&harness.origin.bodies()[0]).unwrap();
        assert_eq!(
            sent["variables"],
            json!({"season": "FALL", "seasonYear": 2026})
        );
    }

    #[tokio::test]
    async fn top_rated_is_capped_at_eight_and_sorted_by_score() {
        let top_rated = (1..=10)
            .map(|id| anime(id, "Top", 6000, Some(60 + id), &[]))
            .collect();
        let page = anime_page(0, vec![], Some(top_rated));
        let harness = Harness::start(Reply::Json(page)).await;
        let body = harness.season(SeasonPeriod::Current).await.unwrap();
        assert_eq!(ids(&body["stats"]["top_rated"]), [10, 9, 8, 7, 6, 5, 4, 3]);
    }

    #[tokio::test]
    async fn empty_season_returns_empty_lists() {
        let harness = Harness::start(Reply::Json(anime_page(0, vec![], Some(vec![])))).await;
        let body = harness.season(SeasonPeriod::Current).await.unwrap();
        assert_eq!(body["total"], 0);
        assert_eq!(body["items"], json!([]));
        assert_eq!(
            body["stats"],
            json!({"sample_size": 0, "genres": [], "top_rated": []})
        );
    }

    #[tokio::test]
    async fn next_season_has_no_stats_and_its_own_cache_key() {
        let harness = Harness::start(Reply::Json(anime_page(3, vec![], None))).await;
        let body = harness.season(SeasonPeriod::Next).await.unwrap();
        assert_eq!(body["period"], "next");
        assert_eq!(body["season"], "winter");
        assert_eq!(body["year"], 2027);
        assert_eq!(body["stats"], Value::Null);
        let sent: Value = serde_json::from_str(&harness.origin.bodies()[0]).unwrap();
        assert_eq!(
            sent["variables"],
            json!({"season": "WINTER", "seasonYear": 2027})
        );
        harness.season(SeasonPeriod::Next).await.unwrap();
        assert_eq!(harness.origin.count(), 1);
        harness.origin.set(Reply::Json(popular_page()));
        harness.season(SeasonPeriod::Current).await.unwrap();
        assert_eq!(harness.origin.count(), 2);
    }

    #[test]
    fn parses_period_with_default_and_rejects_others() {
        assert_eq!(SeasonPeriod::parse(None).unwrap(), SeasonPeriod::Current);
        assert_eq!(
            SeasonPeriod::parse(Some("next")).unwrap(),
            SeasonPeriod::Next
        );
        assert!(matches!(
            SeasonPeriod::parse(Some("otra")),
            Err(ApiError::Invalid(detail)) if detail == "Input should be 'current' or 'next'"
        ));
    }

    #[tokio::test]
    async fn manga_response_and_new_list_window() {
        let page = json!({"data": {"Page": {"media": [manga(7, "Dandadan")]}}});
        let harness = Harness::start(Reply::Json(page)).await;
        let body =
            serde_json::to_value(harness.service.manga(MangaList::New).await.unwrap()).unwrap();
        assert_eq!(body["list"], "new");
        assert_eq!(ids(&body["items"]), [7]);
        assert_eq!(body["items"][0]["chapters"], 120);
        assert_eq!(body["stale"], false);
        let sent: Value = serde_json::from_str(&harness.origin.bodies()[0]).unwrap();
        assert_eq!(sent["variables"]["startedAfter"], 20_260_831);

        let trending = harness.service.manga(MangaList::Trending).await.unwrap();
        assert_eq!(serde_json::to_value(trending).unwrap()["list"], "trending");
        assert_eq!(harness.origin.count(), 2);
    }

    #[tokio::test]
    async fn games_response_contains_the_window() {
        let games =
            json!([{"id": 5, "name": "Ember", "first_release_date": 1_796_340_600, "hypes": 3}]);
        let harness = Harness::start(Reply::Json(games)).await;
        let body = serde_json::to_value(harness.service.games(GameWindow::Quarter).await.unwrap())
            .unwrap();
        assert_eq!(body["window"], "quarter");
        assert_eq!(body["from"], "2027-01-01");
        assert_eq!(body["to"], "2027-04-01");
        assert_eq!(ids(&body["items"]), [5]);
        assert!(harness.origin.bodies()[0].contains("first_release_date >= 1798758000"));
    }

    #[tokio::test]
    async fn games_without_credentials_fail_without_network() {
        let harness = Harness::with(Reply::Json(json!([])), CachePolicy::default(), "").await;
        for window in [GameWindow::Month, GameWindow::Quarter] {
            assert!(matches!(
                harness.service.games(window).await,
                Err(ApiError::Unavailable(GAMES_NOT_CONFIGURED))
            ));
        }
        assert_eq!(harness.origin.count(), 0);
    }

    #[tokio::test]
    async fn repeated_and_concurrent_requests_call_the_origin_once() {
        let harness = Harness::start(Reply::Json(popular_page())).await;
        let requests = (0..10).map(|_| harness.service.anime_season(SeasonPeriod::Current));
        for response in join_all(requests).await {
            response.unwrap();
        }
        harness.season(SeasonPeriod::Current).await.unwrap();
        assert_eq!(harness.origin.count(), 1);
    }

    #[tokio::test]
    async fn reloads_after_three_hours() {
        let harness = Harness::start(Reply::Json(popular_page())).await;
        harness.season(SeasonPeriod::Current).await.unwrap();
        harness.advance(3 * 3600 + 1);
        let body = harness.season(SeasonPeriod::Current).await.unwrap();
        assert_eq!(harness.origin.count(), 2);
        assert_eq!(body["fetched_at"], "2026-12-17T13:00:01Z");
        assert_eq!(body["stale"], false);
    }

    #[tokio::test]
    async fn failed_reload_serves_stale_data_for_24_hours_then_503() {
        let failures = [
            Reply::Status(500, None),
            Reply::Json(json!({"errors": [{"message": "Internal"}]})),
            Reply::Hang,
        ];
        for failure in failures {
            let policy = CachePolicy {
                budget: Duration::from_millis(300),
                ..CachePolicy::default()
            };
            let harness = Harness::with(Reply::Json(popular_page()), policy, "id").await;
            harness.season(SeasonPeriod::Current).await.unwrap();
            harness.origin.set(failure);
            harness.advance(4 * 3600);
            let body = harness.season(SeasonPeriod::Current).await.unwrap();
            assert_eq!(body["stale"], true);
            assert_eq!(body["fetched_at"], "2026-12-17T10:00:00Z");
            assert_eq!(ids(&body["items"]).len(), 9);

            harness.advance(20 * 3600 + 1);
            assert!(matches!(
                harness.season(SeasonPeriod::Current).await,
                Err(ApiError::Unavailable(SEASON_UNAVAILABLE))
            ));
        }
    }

    #[tokio::test]
    async fn failures_without_data_use_each_endpoint_detail() {
        let harness = Harness::start(Reply::Status(500, None)).await;
        assert!(matches!(
            harness.service.anime_season(SeasonPeriod::Next).await,
            Err(ApiError::Unavailable(SEASON_UNAVAILABLE))
        ));
        assert!(matches!(
            harness.service.manga(MangaList::Trending).await,
            Err(ApiError::Unavailable(MANGA_UNAVAILABLE))
        ));
        assert!(matches!(
            harness.service.games(GameWindow::Month).await,
            Err(ApiError::Unavailable(GAMES_UNAVAILABLE))
        ));
    }

    #[tokio::test]
    async fn no_new_call_within_60_seconds_of_a_failure() {
        let harness = Harness::start(Reply::Status(500, None)).await;
        assert!(harness.season(SeasonPeriod::Current).await.is_err());
        harness.origin.set(Reply::Json(popular_page()));
        harness.advance(59);
        assert!(harness.season(SeasonPeriod::Current).await.is_err());
        assert_eq!(harness.origin.count(), 1);
        harness.advance(1);
        assert!(harness.season(SeasonPeriod::Current).await.is_ok());
        assert_eq!(harness.origin.count(), 2);
    }

    #[tokio::test]
    async fn rate_limited_origin_is_not_called_before_retry_after() {
        let harness = Harness::start(Reply::Status(429, Some("120"))).await;
        assert!(harness.season(SeasonPeriod::Current).await.is_err());
        harness.origin.set(Reply::Json(popular_page()));
        assert!(harness.season(SeasonPeriod::Current).await.is_err());
        harness.advance(119);
        assert!(harness.season(SeasonPeriod::Current).await.is_err());
        assert_eq!(harness.origin.count(), 1);
        harness.advance(1);
        assert!(harness.season(SeasonPeriod::Current).await.is_ok());
    }

    #[tokio::test]
    async fn silent_origin_ends_within_the_budget() {
        let policy = CachePolicy {
            budget: Duration::from_millis(200),
            ..CachePolicy::default()
        };
        let harness = Harness::with(Reply::Hang, policy, "id").await;
        let started = std::time::Instant::now();
        assert!(matches!(
            harness.season(SeasonPeriod::Current).await,
            Err(ApiError::Unavailable(_))
        ));
        assert!(harness.service.manga(MangaList::New).await.is_err());
        assert!(harness.service.games(GameWindow::Month).await.is_err());
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[tokio::test]
    async fn season_key_changes_with_the_calendar() {
        let harness = Harness::start(Reply::Json(popular_page())).await;
        harness.season(SeasonPeriod::Current).await.unwrap();
        *harness.now.lock().unwrap() = "2026-12-31T23:30:00Z".parse().unwrap();
        let body = harness.season(SeasonPeriod::Current).await.unwrap();
        assert_eq!(
            (body["season"].clone(), body["year"].clone()),
            (json!("winter"), json!(2027))
        );
        assert_eq!(harness.origin.count(), 2);
    }

    #[tokio::test]
    async fn peek_current_season_never_calls_anilist() {
        let harness = Harness::start(Reply::Json(popular_page())).await;
        assert!(harness.service.peek_current_season().is_none());
        assert_eq!(harness.origin.count(), 0);

        harness.season(SeasonPeriod::Current).await.unwrap();
        let cached = harness.service.peek_current_season().unwrap();
        assert_eq!(cached.data.popular.len(), 11);
        assert_eq!(cached.data.top_rated.len(), 3);
        assert_eq!(
            cached.data.season,
            AnimeSeason {
                season: Season::Fall,
                year: 2026
            }
        );
        assert!(!cached.stale);
        harness.advance(3 * 3600 + 1);
        assert!(harness.service.peek_current_season().unwrap().stale);
        assert_eq!(harness.origin.count(), 1);
    }

    #[tokio::test]
    async fn current_season_loads_and_shares_the_public_cache() {
        let harness = Harness::start(Reply::Json(popular_page())).await;
        let loaded = harness.service.current_season().await.unwrap();
        assert_eq!(loaded.data.popular.len(), 11);
        harness.season(SeasonPeriod::Current).await.unwrap();
        assert_eq!(harness.origin.count(), 1);

        let failing = Harness::start(Reply::Status(500, None)).await;
        assert_eq!(
            failing.service.current_season().await.err(),
            Some(Unavailable)
        );
    }

    #[test]
    fn genre_counts_ignore_repeated_genres_in_one_series() {
        let item = |genres: &[&str]| AnimeItem {
            id: 1,
            title: "Serie".into(),
            title_english: None,
            title_romaji: None,
            cover_url: None,
            cover_color: None,
            score: None,
            popularity: 0,
            episodes: None,
            studio: None,
            genres: genres.iter().map(|genre| (*genre).to_owned()).collect(),
            season: None,
            season_year: None,
            status: None,
            next_episode: None,
        };
        let counts = genre_counts(&[item(&["Drama", "Drama"]), item(&["Drama"])]);
        assert_eq!(
            counts,
            [GenreCount {
                name: "Drama".into(),
                count: 2
            }]
        );
    }
}
