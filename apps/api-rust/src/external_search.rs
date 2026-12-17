//! Cachés de catálogo y enriquecimiento compartidos por las rutas y la importación.

use std::{
    collections::HashMap,
    env,
    sync::Mutex,
    time::{Duration, Instant},
};

use reqwest::{Client, redirect};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    catalog_clients::{AniListClient, IgdbClient, SearchResult},
    collection::EntryUpdate,
    entry_repository::EntryType,
    hltb::HltbClient,
    import_input::python_trim,
};

const HOUR: Duration = Duration::from_secs(3600);
const MINUTE: Duration = Duration::from_secs(60);

pub(crate) struct ExternalSearchService {
    anilist: AniListClient,
    igdb: IgdbClient,
    hltb: HltbClient,
    search_cache: TtlCache<Vec<SearchResult>>,
    failures: TtlCache<()>,
    playtime_cache: TtlCache<GamePlaytime>,
}

#[derive(Serialize)]
pub(crate) struct SearchResponse {
    results: Vec<SearchResult>,
}

#[derive(Clone, Serialize)]
pub(crate) struct GamePlaytime {
    title: String,
    playtime_hours: Option<String>,
}

/// Lo que la entrada ya tiene guardado y el enriquecimiento no debe sobrescribir.
#[derive(Clone, Copy, Default)]
pub(crate) struct StoredCatalogFields {
    pub(crate) season: bool,
    pub(crate) external_ref: bool,
}

pub(crate) struct CatalogSettings {
    pub(crate) anilist_url: String,
    pub(crate) igdb_base_url: String,
    pub(crate) twitch_token_url: String,
    pub(crate) igdb_client_id: String,
    pub(crate) igdb_client_secret: String,
    pub(crate) hltb_base_url: String,
}

impl ExternalSearchService {
    pub(crate) fn from_env() -> Self {
        Self::new(CatalogSettings {
            anilist_url: setting("ANILIST_BASE_URL", "https://graphql.anilist.co"),
            igdb_base_url: setting("IGDB_BASE_URL", "https://api.igdb.com/v4"),
            twitch_token_url: setting("TWITCH_TOKEN_URL", "https://id.twitch.tv/oauth2/token"),
            igdb_client_id: setting("IGDB_CLIENT_ID", ""),
            igdb_client_secret: setting("IGDB_CLIENT_SECRET", ""),
            hltb_base_url: setting("HLTB_BASE_URL", "https://howlongtobeat.com/"),
        })
    }

    pub(crate) fn new(settings: CatalogSettings) -> Self {
        Self {
            anilist: AniListClient {
                url: settings.anilist_url,
            },
            igdb: IgdbClient::new(
                &settings.igdb_base_url,
                settings.twitch_token_url,
                settings.igdb_client_id,
                settings.igdb_client_secret,
            ),
            hltb: HltbClient::new(settings.hltb_base_url),
            search_cache: TtlCache::new(1000, HOUR),
            failures: TtlCache::new(1000, MINUTE),
            playtime_cache: TtlCache::new(500, HOUR),
        }
    }

    pub(crate) async fn search(&self, query: &str, kind: Option<EntryType>) -> SearchResponse {
        let kind_key = kind.map_or("all", EntryType::as_str);
        let key = format!("{}::{kind_key}", python_trim(query).to_lowercase());
        if let Some(results) = self.search_cache.get(&key) {
            return SearchResponse { results };
        }
        if self.failures.get(&key).is_some() {
            return SearchResponse {
                results: Vec::new(),
            };
        }
        let mut results = Vec::new();
        let mut failed = false;
        match http_client(redirect::Policy::none()) {
            Some(client) => {
                let (anime_manga, games) = match kind {
                    None => tokio::join!(
                        self.anilist.search(&client, query, None),
                        self.igdb.search(&client, query),
                    ),
                    Some(EntryType::Game) => {
                        (Some(Vec::new()), self.igdb.search(&client, query).await)
                    }
                    Some(_) => (
                        self.anilist.search(&client, query, kind).await,
                        Some(Vec::new()),
                    ),
                };
                for (provider, response) in [("AniList", anime_manga), ("IGDB", games)] {
                    if let Some(items) = response {
                        results.extend(items);
                    } else {
                        failed = true;
                        eprintln!("Fallo de búsqueda externa en {provider}");
                    }
                }
            }
            None => failed = true,
        }
        results.sort_by_cached_key(|result| result.title.to_lowercase());
        if failed {
            self.failures.insert(key, ());
        } else {
            self.search_cache.insert(key, results.clone());
        }
        SearchResponse { results }
    }

    pub(crate) async fn playtime(&self, title: &str) -> GamePlaytime {
        let key = python_trim(title).to_lowercase();
        if let Some(response) = self.playtime_cache.get(&key) {
            return response;
        }
        let playtime_hours = match http_client(redirect::Policy::limited(30)) {
            Some(client) => self.hltb.search(&client, title).await,
            None => None,
        };
        let response = GamePlaytime {
            title: title.into(),
            playtime_hours,
        };
        self.playtime_cache.insert(key, response.clone());
        response
    }

    pub(crate) async fn enrichment(
        &self,
        title: &str,
        kind: EntryType,
        include_cover: bool,
        stored: StoredCatalogFields,
    ) -> Option<EntryUpdate> {
        let result = self.exact_match(title, kind).await?;
        let external_ref = result.external_ref();
        let mut fields = Map::new();
        if !result.genres.is_empty() {
            fields.insert("genres".into(), Value::from(result.genres));
        }
        if include_cover && let Some(cover) = result.cover_image.filter(|url| !url.is_empty()) {
            fields.insert("cover_image".into(), Value::from(cover));
        }
        if let Some(season) = result.season {
            fields.insert("season".into(), Value::from(season.as_str()));
        }
        let mut update = EntryUpdate::parse(Value::Object(fields)).ok()?;
        update.external_ref = external_ref.map(Some);
        update.keep_unknown_catalog_fields(kind, stored.season, stored.external_ref);
        let changes_something = update.genres.is_some()
            || update.cover_image.is_some()
            || update.season.is_some()
            || update.external_ref.is_some();
        changes_something.then_some(update)
    }

    pub(crate) async fn exact_match(&self, title: &str, kind: EntryType) -> Option<SearchResult> {
        let title_key = title.to_lowercase();
        self.search(title, Some(kind))
            .await
            .results
            .into_iter()
            .find(|item| item.entry_type == kind && item.title.to_lowercase() == title_key)
    }
}

fn setting(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.into())
}

fn http_client(redirect: redirect::Policy) -> Option<Client> {
    Client::builder()
        .redirect(redirect)
        .retry(reqwest::retry::never())
        .build()
        .ok()
}

struct TtlCache<T> {
    state: Mutex<CacheState<T>>,
    capacity: usize,
    ttl: Duration,
}

struct CacheState<T> {
    items: HashMap<String, Cached<T>>,
    access: u64,
}

struct Cached<T> {
    value: T,
    expires: Instant,
    last_access: u64,
}

impl<T: Clone> TtlCache<T> {
    fn new(capacity: usize, ttl: Duration) -> Self {
        Self {
            state: Mutex::new(CacheState {
                items: HashMap::new(),
                access: 0,
            }),
            capacity,
            ttl,
        }
    }

    fn get(&self, key: &str) -> Option<T> {
        let mut state = self.state.lock().expect("lock de caché externa");
        state.access += 1;
        let access = state.access;
        let item = state.items.get_mut(key)?;
        if item.expires <= Instant::now() {
            state.items.remove(key);
            return None;
        }
        item.last_access = access;
        Some(item.value.clone())
    }

    fn insert(&self, key: String, value: T) {
        let mut state = self.state.lock().expect("lock de caché externa");
        let now = Instant::now();
        state.items.retain(|_, item| item.expires > now);
        if state.items.len() == self.capacity
            && !state.items.contains_key(&key)
            && let Some(oldest) = state
                .items
                .iter()
                .min_by_key(|(_, item)| item.last_access)
                .map(|(key, _)| key.clone())
        {
            state.items.remove(&oldest);
        }
        state.access += 1;
        let last_access = state.access;
        state.items.insert(
            key,
            Cached {
                value,
                expires: now + self.ttl,
                last_access,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use axum::{Json, Router, routing::post};
    use serde_json::json;

    use super::*;
    use crate::entry_repository::{ExternalRef, ExternalSource, Season};

    async fn serve(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        url
    }

    async fn service() -> ExternalSearchService {
        let anilist = serve(Router::new().route(
            "/",
            post(|| async {
                Json(json!({"data": {"Page": {"media": [
                    {"id": 154587, "title": {"english": "Frieren", "romaji": "Sousou no Frieren"},
                     "season": "FALL", "seasonYear": 2023, "genres": ["Adventure", "Drama"]}
                ]}}}))
            }),
        ))
        .await;
        let igdb = serve(
            Router::new()
                .route(
                    "/token",
                    post(|| async { Json(json!({"access_token": "token", "expires_in": 7200})) }),
                )
                .route(
                    "/games",
                    post(|| async {
                        Json(json!([{"id": 1942, "name": "The Witcher 3",
                                     "genres": [{"name": "Role-playing (RPG)"}]}]))
                    }),
                ),
        )
        .await;
        ExternalSearchService::new(CatalogSettings {
            anilist_url: anilist,
            igdb_base_url: igdb.clone(),
            twitch_token_url: format!("{igdb}/token"),
            igdb_client_id: "client".into(),
            igdb_client_secret: "secret".into(),
            hltb_base_url: "http://127.0.0.1:9/".into(),
        })
    }

    fn anilist_ref(id: &str) -> Option<Option<ExternalRef>> {
        Some(Some(ExternalRef {
            source: ExternalSource::AniList,
            id: id.into(),
        }))
    }

    #[tokio::test]
    async fn anime_enrichment_adds_season_and_external_ref_when_missing() {
        let service = service().await;

        let update = service
            .enrichment(
                "Frieren",
                EntryType::Anime,
                false,
                StoredCatalogFields::default(),
            )
            .await
            .unwrap();

        assert_eq!(update.season, Some(Some(Season::Fall)));
        assert_eq!(update.external_ref, anilist_ref("154587"));
        assert_eq!(
            update.genres,
            Some(Some(vec!["Adventure".to_owned(), "Drama".to_owned()]))
        );
    }

    #[tokio::test]
    async fn enrichment_never_overwrites_stored_season_or_external_ref() {
        let service = service().await;
        let stored = StoredCatalogFields {
            season: true,
            external_ref: true,
        };

        let update = service
            .enrichment("Frieren", EntryType::Anime, false, stored)
            .await
            .unwrap();

        assert_eq!(update.season, None);
        assert_eq!(update.external_ref, None);
        assert!(update.genres.is_some());
    }

    #[tokio::test]
    async fn manga_and_game_enrichment_add_external_ref_without_season() {
        let service = service().await;

        let manga = service
            .enrichment(
                "Frieren",
                EntryType::Manga,
                false,
                StoredCatalogFields::default(),
            )
            .await
            .unwrap();
        assert_eq!(manga.season, None);
        assert_eq!(manga.external_ref, anilist_ref("154587"));

        let game = service
            .enrichment(
                "The Witcher 3",
                EntryType::Game,
                false,
                StoredCatalogFields::default(),
            )
            .await
            .unwrap();
        assert_eq!(game.season, None);
        assert_eq!(
            game.external_ref,
            Some(Some(ExternalRef {
                source: ExternalSource::Igdb,
                id: "1942".into(),
            }))
        );
    }

    #[tokio::test]
    async fn enrichment_without_exact_match_changes_nothing() {
        let service = service().await;

        let update = service
            .enrichment(
                "Frieren 2",
                EntryType::Anime,
                false,
                StoredCatalogFields::default(),
            )
            .await;

        assert!(update.is_none());
    }
}
