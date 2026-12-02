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

impl ExternalSearchService {
    pub(crate) fn from_env() -> Self {
        Self {
            anilist: AniListClient {
                url: setting("ANILIST_BASE_URL", "https://graphql.anilist.co"),
            },
            igdb: IgdbClient::new(
                &setting("IGDB_BASE_URL", "https://api.igdb.com/v4"),
                setting("TWITCH_TOKEN_URL", "https://id.twitch.tv/oauth2/token"),
                setting("IGDB_CLIENT_ID", ""),
                setting("IGDB_CLIENT_SECRET", ""),
            ),
            hltb: HltbClient::new(setting("HLTB_BASE_URL", "https://howlongtobeat.com/")),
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
    ) -> Option<EntryUpdate> {
        let result = self.exact_match(title, kind).await?;
        let mut fields = Map::new();
        if !result.genres.is_empty() {
            fields.insert("genres".into(), Value::from(result.genres));
        }
        if include_cover && let Some(cover) = result.cover_image.filter(|url| !url.is_empty()) {
            fields.insert("cover_image".into(), Value::from(cover));
        }
        if fields.is_empty() {
            return None;
        }
        EntryUpdate::parse(Value::Object(fields)).ok()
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
