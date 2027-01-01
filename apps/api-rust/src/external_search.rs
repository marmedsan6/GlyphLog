//! Cachés de catálogo y enriquecimiento compartidos por las rutas y la importación.

use std::{
    collections::HashMap,
    env,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use reqwest::{Client, redirect};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    catalog_clients::{AniListClient, IgdbClient, SearchResult},
    catalog_image::{CatalogImages, ImageSigner},
    catalog_queue,
    collection::EntryUpdate,
    entry_repository::{EntryType, ReleaseLookup, ReleaseStatus},
    import_input::python_trim,
    trakt_client::{ScreenIds, TraktClient},
    work::{DetailSource, Work, WorkKind},
    work_clients::{Fetched, SimklClient, SteamClient, Unreachable},
};

const HOUR: Duration = Duration::from_secs(3600);
const MINUTE: Duration = Duration::from_secs(60);
/// Plazo total de cada catálogo en una búsqueda, reintentos incluidos: alguien está esperando.
const SEARCH_DEADLINE: Duration = Duration::from_secs(6);

pub(crate) struct ExternalSearchService {
    pub(crate) listings: crate::listing_service::Listings,
    pub(crate) anilist: AniListClient,
    pub(crate) igdb: IgdbClient,
    search_cache: TtlCache<Vec<SearchResult>>,
    /// Obras de AniList pedidas por id: una lista larga que topa con el límite de peticiones
    /// sigue donde se quedó al importarla otra vez. `None` es que no la tiene.
    works: TtlCache<Option<SearchResult>>,
    failures: TtlCache<()>,
    /// Búsquedas de la misma clave que están en curso: comparten una sola consulta.
    searches: SingleFlight<SearchResponse>,
    playtime_cache: TtlCache<GamePlaytime>,
    /// Lo mismo para las consultas de tiempo de juego.
    playtimes: SingleFlight<GamePlaytime>,
    simkl: SimklClient,
    steam: SteamClient,
    pub(crate) trakt: TraktClient,
    pub(crate) images: CatalogImages,
    /// Turno de las consultas que nadie está esperando. Es uno para todos porque la cuota
    /// del catálogo la comparten todas las cuentas. Guarda cuándo acabó la anterior.
    background_turn: tokio::sync::Mutex<Option<tokio::time::Instant>>,
    background_pause: Duration,
    /// Entradas pendientes de completar, por cuenta.
    pub(crate) queues: catalog_queue::Queues,
}

#[derive(utoipa::ToSchema, Clone, Serialize)]
#[schema(as = ExternalSearchResponse)]
pub(crate) struct SearchResponse {
    pub(crate) results: Vec<SearchResult>,
    #[serde(skip)]
    pub(crate) failed: bool,
}

#[derive(utoipa::ToSchema, Clone, Serialize)]
#[schema(as = GamePlaytimeResponse)]
pub(crate) struct GamePlaytime {
    title: String,
    #[schema(required, pattern = r"^[0-9]+\.[0-9]{2}$")]
    playtime_hours: Option<String>,
}

/// Lo que la entrada ya tiene guardado y el enriquecimiento no debe sobrescribir.
#[derive(Clone, Copy, Default)]
pub(crate) struct StoredCatalogFields {
    pub(crate) season: bool,
    pub(crate) external_ref: bool,
    pub(crate) year: Option<i32>,
}

#[derive(Default)]
pub(crate) struct CatalogSettings {
    pub(crate) anilist_url: String,
    pub(crate) igdb_base_url: String,
    pub(crate) twitch_token_url: String,
    pub(crate) igdb_client_id: String,
    pub(crate) igdb_client_secret: String,
    pub(crate) simkl_url: String,
    /// Sin él no se pregunta a Simkl y sus notas no aparecen.
    pub(crate) simkl_client_id: String,
    pub(crate) steam_url: String,
    pub(crate) trakt_url: String,
    /// Sin él no se buscan series ni películas. Se pueden añadir a mano.
    pub(crate) trakt_client_id: String,
    pub(crate) trakt_image_url: String,
    /// Firma las direcciones de las imágenes guardadas.
    pub(crate) image_secret: String,
    /// Espera mínima entre dos consultas de segundo plano.
    pub(crate) background_pause: Duration,
}

impl ExternalSearchService {
    pub(crate) fn from_env() -> Self {
        Self::new(CatalogSettings {
            anilist_url: setting("ANILIST_BASE_URL", "https://graphql.anilist.co"),
            igdb_base_url: setting("IGDB_BASE_URL", "https://api.igdb.com/v4"),
            twitch_token_url: setting("TWITCH_TOKEN_URL", "https://id.twitch.tv/oauth2/token"),
            igdb_client_id: setting("IGDB_CLIENT_ID", ""),
            igdb_client_secret: setting("IGDB_CLIENT_SECRET", ""),
            simkl_url: setting("SIMKL_BASE_URL", "https://api.simkl.com"),
            simkl_client_id: setting("SIMKL_CLIENT_ID", ""),
            steam_url: setting("STEAM_BASE_URL", "https://api.steampowered.com"),
            trakt_url: setting("TRAKT_BASE_URL", "https://api.trakt.tv"),
            trakt_client_id: setting("TRAKT_CLIENT_ID", ""),
            trakt_image_url: setting("TRAKT_IMAGE_BASE_URL", "https://media.trakt.tv"),
            image_secret: setting("SECRET_KEY", ""),
            // AniList, degradada, admite 30 peticiones por minuto (90 en condiciones
            // normales): a una cada tres segundos quedan 10 para quien está buscando.
            background_pause: Duration::from_secs(3),
        })
    }

    pub(crate) fn new(settings: CatalogSettings) -> Self {
        let signer = ImageSigner::new(&settings.image_secret);
        Self {
            listings: Default::default(),
            anilist: AniListClient {
                url: settings.anilist_url,
                limited_until: Default::default(),
            },
            igdb: IgdbClient::new(
                &settings.igdb_base_url,
                settings.twitch_token_url,
                settings.igdb_client_id,
                settings.igdb_client_secret,
            ),
            search_cache: TtlCache::new(1000, HOUR),
            works: TtlCache::new(10_000, HOUR),
            failures: TtlCache::new(1000, MINUTE),
            searches: SingleFlight::default(),
            playtime_cache: TtlCache::new(500, HOUR),
            playtimes: SingleFlight::default(),
            simkl: SimklClient {
                base_url: settings.simkl_url,
                client_id: settings.simkl_client_id,
            },
            steam: SteamClient {
                base_url: settings.steam_url,
            },
            trakt: TraktClient::new(settings.trakt_url, settings.trakt_client_id, signer.clone()),
            images: CatalogImages::new(settings.trakt_image_url, signer),
            background_turn: tokio::sync::Mutex::default(),
            background_pause: settings.background_pause,
            queues: catalog_queue::Queues::default(),
        }
    }

    pub(crate) async fn search(&self, query: &str, kind: Option<EntryType>) -> SearchResponse {
        let kind_key = kind.map_or("all", EntryType::as_str);
        let key = format!("{}::{kind_key}", python_trim(query).to_lowercase());
        if let Some(results) = self.search_cache.get(&key) {
            return SearchResponse {
                results,
                failed: false,
            };
        }
        if self.failures.get(&key).is_some() {
            return SearchResponse {
                results: Vec::new(),
                failed: true,
            };
        }
        // Las búsquedas iguales que llegan a la vez comparten una sola consulta: la cuota
        // de AniList es de 30 peticiones por minuto para toda la aplicación.
        let mut turn = self.searches.join(&key).await;
        if let Some(shared) = turn.shared() {
            return shared;
        }
        // La consulta anterior pudo terminar mientras esta esperaba su turno.
        if let Some(results) = self.search_cache.get(&key) {
            return turn.publish(SearchResponse {
                results,
                failed: false,
            });
        }
        if self.failures.get(&key).is_some() {
            return turn.publish(SearchResponse {
                results: Vec::new(),
                failed: true,
            });
        }
        let mut results = Vec::new();
        let mut failed = false;
        let mut limited = false;
        match http_client(redirect::Policy::none()) {
            Some(client) => {
                let anilist = async {
                    match kind {
                        None | Some(EntryType::Anime | EntryType::Manga) => {
                            self.anilist.search(&client, query, kind).await
                        }
                        Some(_) => Some(Vec::new()),
                    }
                };
                let igdb = async {
                    match kind {
                        None | Some(EntryType::Game) => self.igdb.search(&client, query).await,
                        Some(_) => Some(Vec::new()),
                    }
                };
                let trakt = async {
                    match kind {
                        None | Some(EntryType::Series | EntryType::Movie)
                            if self.trakt.is_configured() =>
                        {
                            self.trakt
                                .search(&client, query, kind.map(WorkKind::from))
                                .await
                        }
                        _ => Some(Vec::new()),
                    }
                };
                // Un catálogo que no llega a tiempo cuenta como fallido y no retrasa a los demás.
                let (anime_manga, games, screen) = tokio::join!(
                    tokio::time::timeout(SEARCH_DEADLINE, anilist),
                    tokio::time::timeout(SEARCH_DEADLINE, igdb),
                    tokio::time::timeout(SEARCH_DEADLINE, trakt),
                );
                let (anime_manga, games, screen) = (
                    anime_manga.ok().flatten(),
                    games.ok().flatten(),
                    screen.ok().flatten(),
                );
                limited = anime_manga.is_none() && self.anilist.limit_wait().is_some();
                for (provider, response) in
                    [("AniList", anime_manga), ("IGDB", games), ("Trakt", screen)]
                {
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
        // find_work necesita la relevancia original de la fuente individual.
        if kind.is_none() {
            results.sort_by_cached_key(|result| result.title.to_lowercase());
        }
        failed |= match kind {
            Some(EntryType::Game) => !self.igdb.has_credentials(),
            Some(EntryType::Series | EntryType::Movie) => !self.trakt.is_configured(),
            _ => false,
        };
        if limited {
            // La pausa de AniList ya evita insistir, y el fallo no debe durar más que ella.
        } else if failed {
            self.failures.insert(key, ());
        } else {
            self.search_cache.insert(key, results.clone());
        }
        turn.publish(SearchResponse { results, failed })
    }

    pub(crate) async fn playtime(&self, title: &str) -> GamePlaytime {
        let key = python_trim(title).to_lowercase();
        let unknown = || GamePlaytime {
            title: title.into(),
            playtime_hours: None,
        };
        if let Some(response) = self.playtime_cache.get(&key) {
            return response;
        }
        // Las claves de búsqueda acaban en el tipo, así que este sufijo no choca con ellas.
        let failure_key = format!("{key}::playtime");
        if self.failures.get(&failure_key).is_some() {
            return unknown();
        }
        // Las peticiones iguales que llegan a la vez comparten una sola consulta a IGDB.
        let mut turn = self.playtimes.join(&key).await;
        if let Some(shared) = turn.shared() {
            return shared;
        }
        if let Some(response) = self.playtime_cache.get(&key) {
            return turn.publish(response);
        }
        if self.failures.get(&failure_key).is_some() {
            return turn.publish(unknown());
        }
        let mut response = unknown();
        let playtime = match http_client(redirect::Policy::none()) {
            Some(client) => self.igdb.playtime(&client, title).await,
            None => None,
        };
        if let Some(hours) = playtime {
            response.playtime_hours = hours;
            self.playtime_cache.insert(key, response.clone());
        } else {
            eprintln!("Fallo al consultar el tiempo de juego en IGDB");
            self.failures.insert(failure_key, ());
        }
        turn.publish(response)
    }

    pub(crate) async fn release(&self, kind: EntryType, id: &str) -> Option<ReleaseStatus> {
        let client = http_client(redirect::Policy::none())?;
        self.anilist.release(&client, kind, id).await
    }

    /// Hasta 50 obras de AniList por su id, o por el de MyAnimeList, y los ids a los que no ha
    /// contestado. Sin `ask` solo mira lo que ya se ha pedido antes.
    pub(crate) async fn anilist_works(
        &self,
        kind: EntryType,
        ids: &[i64],
        mal: bool,
        ask: bool,
    ) -> (Vec<(i64, SearchResult)>, Vec<i64>) {
        let mut works = Vec::new();
        let mut missing = Vec::new();
        for &id in ids {
            match self.works.get(&work_key(kind, mal, &id.to_string())) {
                Some(work) => works.extend(work.map(|work| (id, work))),
                None => missing.push(id),
            }
        }
        if missing.is_empty() {
            return (works, missing);
        }
        let client = http_client(redirect::Policy::none()).filter(|_| ask);
        let found = match client {
            Some(client) => self.anilist.batch(&client, kind, &missing, mal).await,
            None => None,
        };
        let Some(found) = found else {
            return (works, missing);
        };
        let mut found: HashMap<_, _> = found.into_iter().collect();
        for id in missing {
            let work = found.remove(&id);
            if let Some(work) = work.as_ref().filter(|_| mal)
                && let Some(id) = &work.external_id
            {
                self.works
                    .insert(work_key(kind, false, id), Some(work.clone()));
            }
            self.works
                .insert(work_key(kind, mal, &id.to_string()), work.clone());
            works.extend(work.map(|work| (id, work)));
        }
        (works, Vec::new())
    }

    /// Obra de AniList que ya se pidió por id en la última hora.
    pub(crate) fn known_work(&self, kind: EntryType, id: &str) -> Option<SearchResult> {
        self.works.get(&work_key(kind, false, id)).flatten()
    }

    pub(crate) fn has_simkl(&self) -> bool {
        self.simkl.is_configured()
    }

    pub(crate) fn has_trakt(&self) -> bool {
        self.trakt.is_configured()
    }

    /// Serie o película de Trakt con ese id de IMDb o TMDB, si ya se había buscado.
    pub(crate) fn known_screen(
        &self,
        kind: EntryType,
        ids: &ScreenIds,
    ) -> Option<Option<SearchResult>> {
        self.trakt.already_found(kind.into(), ids)
    }

    pub(crate) async fn find_screen(
        &self,
        kind: EntryType,
        ids: &ScreenIds,
    ) -> Result<Option<SearchResult>, Unreachable> {
        let client = http_client(redirect::Policy::none()).ok_or(Unreachable)?;
        self.trakt.find(&client, kind.into(), ids).await
    }

    /// Pide la obra a una fuente. Tras un fallo no se insiste durante un minuto.
    pub(crate) async fn work(
        &self,
        source: DetailSource,
        kind: EntryType,
        id: &str,
        known: &Work,
    ) -> Fetched {
        let key = format!("{id}::{}::work", source.storage(kind));
        if self.failures.get(&key).is_some() {
            return Err(Unreachable);
        }
        let client = http_client(redirect::Policy::none()).ok_or(Unreachable)?;
        let fetched = match source {
            DetailSource::AniList => self.anilist.work(&client, id).await,
            DetailSource::Igdb if !self.igdb.has_credentials() => Err(Unreachable),
            DetailSource::Igdb => self.igdb.work(&client, id, known).await,
            DetailSource::Simkl => {
                let lookup = match kind {
                    EntryType::Series | EntryType::Movie => known.imdb_id.as_deref(),
                    _ => Some(id),
                };
                match lookup {
                    Some(lookup) => {
                        self.simkl
                            .work(&client, kind.into(), lookup, known.simkl_id)
                            .await
                    }
                    None => Ok(Work::default()),
                }
            }
            DetailSource::Trakt if !self.trakt.is_configured() => Err(Unreachable),
            DetailSource::Trakt => self.trakt.work(&client, kind.into(), id).await,
            DetailSource::Steam => match known.steam_id {
                Some(app) => self.steam.reviews(&client, app).await,
                None => Ok(Work::default()),
            },
        };
        if fetched.is_err() {
            eprintln!("Fallo al pedir la ficha de una obra a {}", source.as_str());
            self.failures.insert(key, ());
        }
        fetched
    }

    pub(crate) async fn enrichment(
        &self,
        title: &str,
        kind: EntryType,
        include_cover: bool,
        stored: StoredCatalogFields,
    ) -> Option<EntryUpdate> {
        let result = self.exact_match(title, kind, stored.year).await?;
        result.into_update(kind, include_cover, stored)
    }

    /// `enrichment` en serie y espaciado, para completar muchas entradas sin prisa. El
    /// `Mutex` de Tokio atiende por orden de llegada: varias importaciones se alternan.
    /// `Err` es la pausa que pide AniList: la obra no se ha podido consultar.
    pub(crate) async fn background_enrichment(
        &self,
        title: &str,
        kind: EntryType,
        include_cover: bool,
        stored: StoredCatalogFields,
    ) -> Result<Option<EntryUpdate>, Duration> {
        let anilist = matches!(kind, EntryType::Anime | EntryType::Manga);
        let limit = || self.anilist.limit_wait().filter(|_| anilist);
        let mut last = self.background_turn.lock().await;
        if let Some(last) = *last {
            tokio::time::sleep_until(last + self.background_pause).await;
        }
        if let Some(wait) = limit() {
            return Err(wait);
        }
        let update = self.enrichment(title, kind, include_cover, stored).await;
        *last = Some(tokio::time::Instant::now());
        match limit() {
            Some(wait) if update.is_none() => Err(wait),
            _ => Ok(update),
        }
    }

    /// En series y películas el título no basta: hay varias «Dune». Se compara también el año
    /// y, sin él, solo vale una coincidencia única.
    pub(crate) async fn exact_match(
        &self,
        title: &str,
        kind: EntryType,
        year: Option<i32>,
    ) -> Option<SearchResult> {
        let title_key = title.to_lowercase();
        let mut matches = self
            .search(title, Some(kind))
            .await
            .results
            .into_iter()
            .filter(|item| item.entry_type == kind && item.title.to_lowercase() == title_key);
        if !matches!(kind, EntryType::Series | EntryType::Movie) {
            return matches.next();
        }
        if let Some(year) = year {
            return matches.find(|item| item.year == Some(year.into()));
        }
        let found = matches.next();
        found.filter(|_| matches.next().is_none())
    }
}

fn work_key(kind: EntryType, mal: bool, id: &str) -> String {
    let source = if mal { "mal" } else { "anilist" };
    format!("{}::{source}::{id}", kind.as_str())
}

impl SearchResult {
    /// Lo que esta obra aporta a una entrada, sin pisar lo que ya tiene.
    pub(crate) fn into_update(
        self,
        kind: EntryType,
        include_cover: bool,
        stored: StoredCatalogFields,
    ) -> Option<EntryUpdate> {
        let external_ref = self.external_ref();
        let mut fields = Map::new();
        if !self.genres.is_empty() {
            fields.insert("genres".into(), Value::from(self.genres));
        }
        if include_cover && let Some(cover) = self.cover_image.filter(|url| !url.is_empty()) {
            fields.insert("cover_image".into(), Value::from(cover));
        }
        if let Some(season) = self.season {
            fields.insert("season".into(), Value::from(season.as_str()));
        }
        let mut update = EntryUpdate::parse(Value::Object(fields)).ok()?;
        if let (Some(status), Some(id)) = (self.release_status, self.external_id) {
            update.release = Some(ReleaseLookup {
                kind,
                id,
                status: Some(status),
            });
        }
        update.external_ref = external_ref.map(Some);
        update.keep_unknown_catalog_fields(kind, stored.season, stored.external_ref);
        let changes_something = update.genres.is_some()
            || update.cover_image.is_some()
            || update.season.is_some()
            || update.external_ref.is_some()
            || update.release.is_some();
        changes_something.then_some(update)
    }
}

pub(crate) fn setting(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.into())
}

fn http_client(redirect: redirect::Policy) -> Option<Client> {
    Client::builder()
        .redirect(redirect)
        .retry(reqwest::retry::never())
        .build()
        .ok()
}

pub(crate) struct TtlCache<T> {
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
    pub(crate) fn new(capacity: usize, ttl: Duration) -> Self {
        Self {
            state: Mutex::new(CacheState {
                items: HashMap::new(),
                access: 0,
            }),
            capacity,
            ttl,
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<T> {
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

    pub(crate) fn insert(&self, key: String, value: T) {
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

/// Una consulta por clave. Mientras la primera corre, las que llegan con la misma clave
/// esperan su turno y reciben su resultado, aunque sea parcial: sin esto, veinte búsquedas
/// iguales con la caché vacía son veinte peticiones a cada catálogo.
pub(crate) struct SingleFlight<T> {
    /// Claves en curso. Se vacían al terminar, así que el mapa no crece sin límite.
    flights: Mutex<HashMap<String, Flight<T>>>,
}

/// La consulta en curso de una clave, con su resultado cuando termina.
type Flight<T> = Arc<tokio::sync::Mutex<Option<T>>>;

impl<T> Default for SingleFlight<T> {
    fn default() -> Self {
        Self {
            flights: Mutex::default(),
        }
    }
}

impl<T: Clone> SingleFlight<T> {
    /// Se apunta a la consulta de `key` y espera el turno. Mientras espera, otra petición
    /// pudo terminarla o quedarse sin cliente: al llegar aquí se mira el resultado y, si no
    /// lo hay, consulta esta petición.
    async fn join(&self, key: &str) -> Turn<'_, T> {
        let flight = self
            .flights
            .lock()
            .expect("lock de consultas en curso")
            .entry(key.to_owned())
            .or_default()
            .clone();
        let result = flight.clone().lock_owned().await;
        Turn {
            flights: &self.flights,
            key: key.to_owned(),
            flight,
            result,
        }
    }
}

/// Turno de una clave. Quien lo suelta la borra del mapa, también si le cancelan la petición.
struct Turn<'a, T> {
    flights: &'a Mutex<HashMap<String, Flight<T>>>,
    key: String,
    flight: Flight<T>,
    /// `None` es que no hay resultado todavía y la consulta es de quien mira.
    result: tokio::sync::OwnedMutexGuard<Option<T>>,
}

impl<T: Clone> Turn<'_, T> {
    /// Lo que devolvió la consulta que acaba de terminar, para las que esperaban.
    fn shared(&self) -> Option<T> {
        self.result.clone()
    }

    /// Deja el resultado a las que esperan y lo devuelve.
    fn publish(&mut self, value: T) -> T {
        *self.result = Some(value.clone());
        value
    }
}

impl<T> Drop for Turn<'_, T> {
    fn drop(&mut self) {
        let mut flights = self.flights.lock().expect("lock de consultas en curso");
        // Solo se borra el turno propio: otra petición pudo abrir el suyo mientras esta
        // corría y es de ella la clave que hay ahora en el mapa.
        if flights
            .get(&self.key)
            .is_some_and(|flight| Arc::ptr_eq(flight, &self.flight))
        {
            flights.remove(&self.key);
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::{Json, Router, routing::post};
    use futures_util::future::join_all;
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
                     "status": "FINISHED", "season": "FALL", "seasonYear": 2023, "genres": ["Adventure", "Drama"]}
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
            ..CatalogSettings::default()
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
            update.release.unwrap().status,
            Some(ReleaseStatus::Finished)
        );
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
            year: None,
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

    type Queries = std::sync::Arc<Mutex<Vec<String>>>;

    /// IGDB falso: `/games` devuelve «The Witcher 3» y `/game_time_to_beats`, lo que se pida.
    /// Con `failures` > 0, las primeras consultas de tiempo responden 500.
    async fn playtime_service(
        times: Value,
        failures: usize,
        client_id: &str,
    ) -> (ExternalSearchService, Queries) {
        let queries = Queries::default();
        let remaining = std::sync::Arc::new(Mutex::new(failures));
        let app = Router::new()
            .route(
                "/token",
                post(|| async { Json(json!({"access_token": "token", "expires_in": 7200})) }),
            )
            .route(
                "/games",
                post({
                    let queries = queries.clone();
                    move |body: String| async move {
                        queries.lock().unwrap().push(body);
                        Json(json!([
                            {"id": 1, "name": "The Witcher 3: Blood and Wine"},
                            {"id": 1942, "name": "The Witcher 3"},
                            {"id": 7, "name": "The Witcher 3"}
                        ]))
                    }
                }),
            )
            .route(
                "/game_time_to_beats",
                post({
                    let queries = queries.clone();
                    move |body: String| async move {
                        queries.lock().unwrap().push(body);
                        let mut remaining = remaining.lock().unwrap();
                        if *remaining > 0 {
                            *remaining -= 1;
                            return Err(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
                        }
                        Ok(Json(times))
                    }
                }),
            );
        let igdb = serve(app).await;
        let service = ExternalSearchService::new(CatalogSettings {
            anilist_url: "http://127.0.0.1:9/".into(),
            igdb_base_url: igdb.clone(),
            twitch_token_url: format!("{igdb}/token"),
            igdb_client_id: client_id.into(),
            igdb_client_secret: "secret".into(),
            ..CatalogSettings::default()
        });
        (service, queries)
    }

    #[tokio::test]
    async fn playtime_uses_the_hastily_time_of_the_game_with_the_same_title() {
        let times = json!([{"game_id": 1942, "hastily": 185400, "normally": 370800}]);
        let (service, queries) = playtime_service(times, 0, "client").await;

        let response = service.playtime("  the  WITCHER 3 ").await;

        assert_eq!(response.playtime_hours.as_deref(), Some("51.50"));
        assert_eq!(
            queries.lock().unwrap()[1],
            "fields hastily,count; where game_id = (1942,7);"
        );
        service.playtime("  the  WITCHER 3 ").await;
        assert_eq!(queries.lock().unwrap().len(), 2, "la respuesta se cachea");
    }

    #[tokio::test]
    async fn playtime_prefers_the_homonym_timed_by_more_players() {
        let times = json!([
            {"game_id": 7, "hastily": 3600, "count": 1},
            {"game_id": 1942, "hastily": 185400, "count": 34},
            {"game_id": 8, "count": 90}
        ]);
        let (service, _) = playtime_service(times, 0, "client").await;

        let response = service.playtime("The Witcher 3").await;

        assert_eq!(response.playtime_hours.as_deref(), Some("51.50"));
    }

    #[tokio::test]
    async fn playtime_is_null_without_an_equal_title() {
        let (service, queries) = playtime_service(json!([{"hastily": 3600}]), 0, "client").await;

        let response = service.playtime("The Witcher").await;

        assert_eq!(response.playtime_hours, None);
        assert_eq!(queries.lock().unwrap().len(), 1, "no se pide ningún tiempo");
    }

    #[tokio::test]
    async fn playtime_is_null_when_the_time_is_missing_or_zero() {
        for times in [
            json!([]),
            json!([{"game_id": 1942, "normally": 3600}]),
            json!([{"game_id": 1942, "hastily": 0}]),
        ] {
            let (service, _) = playtime_service(times.clone(), 0, "client").await;

            let response = service.playtime("The Witcher 3").await;

            assert_eq!(response.playtime_hours, None, "{times}");
        }
    }

    #[tokio::test]
    async fn playtime_failure_is_not_cached_as_an_answer() {
        let (mut service, queries) =
            playtime_service(json!([{"hastily": 3600}]), 1, "client").await;

        assert_eq!(service.playtime("The Witcher 3").await.playtime_hours, None);
        assert!(service.playtime_cache.get("the witcher 3").is_none());
        // Mientras dura la caché de fallos no se insiste contra IGDB.
        assert_eq!(service.playtime("The Witcher 3").await.playtime_hours, None);
        assert_eq!(queries.lock().unwrap().len(), 2);

        service.failures = TtlCache::new(1, Duration::ZERO);
        let response = service.playtime("The Witcher 3").await;

        assert_eq!(response.playtime_hours.as_deref(), Some("1.00"));
    }

    #[tokio::test]
    async fn playtime_without_credentials_is_null_and_asks_nothing() {
        let (service, queries) = playtime_service(json!([{"hastily": 3600}]), 0, "").await;

        let response = service.playtime("The Witcher 3").await;

        assert_eq!(response.playtime_hours, None);
        assert!(queries.lock().unwrap().is_empty());
    }

    /// Cuenta las llamadas a cada proveedor. Con `rendezvous`, ninguno responde hasta que
    /// han llegado los dos.
    async fn counted_service(
        rendezvous: bool,
        anilist_status: u16,
    ) -> (ExternalSearchService, Queries) {
        let calls = Queries::default();
        let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(2));
        let meet = move |name: &'static str,
                         calls: Queries,
                         barrier: std::sync::Arc<tokio::sync::Barrier>| async move {
            calls.lock().unwrap().push(name.to_owned());
            if rendezvous {
                barrier.wait().await;
            }
        };
        let app = Router::new()
            .route(
                "/anilist",
                post({
                    let (calls, barrier) = (calls.clone(), barrier.clone());
                    move || async move {
                        meet("anilist", calls, barrier).await;
                        (
                            axum::http::StatusCode::from_u16(anilist_status).unwrap(),
                            Json(json!({"data": {"anime": {"media": [{"title": {"romaji": "B"}}]},
                                                  "Page": {"media": [{"title": {"romaji": "B"}}]}}})),
                        )
                    }
                }),
            )
            .route(
                "/token",
                post(|| async { Json(json!({"access_token": "token", "expires_in": 7200})) }),
            )
            .route(
                "/games",
                post({
                    let calls = calls.clone();
                    move || async move {
                        meet("igdb", calls, barrier).await;
                        Json(json!([{"name": "A"}]))
                    }
                }),
            );
        let url = serve(app).await;
        let service = ExternalSearchService::new(CatalogSettings {
            anilist_url: format!("{url}/anilist"),
            igdb_base_url: url.clone(),
            twitch_token_url: format!("{url}/token"),
            igdb_client_id: "client".into(),
            igdb_client_secret: "secret".into(),
            ..CatalogSettings::default()
        });
        (service, calls)
    }

    async fn titles(
        service: &ExternalSearchService,
        query: &str,
        kind: Option<EntryType>,
    ) -> Vec<String> {
        let response = service.search(query, kind).await;
        response
            .results
            .into_iter()
            .map(|item| item.title)
            .collect()
    }

    #[tokio::test]
    async fn search_asks_both_catalogs_at_once_and_caches_by_query_and_type() {
        let (service, calls) = counted_service(true, 200).await;
        assert_eq!(titles(&service, "frieren", None).await, ["A", "B"]);
        assert_eq!(titles(&service, "  FRIEREN ", None).await, ["A", "B"]);
        assert_eq!(
            calls.lock().unwrap().len(),
            2,
            "segunda respuesta desde caché"
        );

        let (service, calls) = counted_service(false, 200).await;
        assert_eq!(titles(&service, "x", Some(EntryType::Anime)).await, ["B"]);
        assert_eq!(*calls.lock().unwrap(), ["anilist"]);
        assert_eq!(titles(&service, "x", Some(EntryType::Game)).await, ["A"]);
        assert_eq!(*calls.lock().unwrap(), ["anilist", "igdb"]);
    }

    #[tokio::test]
    async fn a_failing_catalog_keeps_the_other_and_is_not_cached_as_an_answer() {
        let (mut service, calls) = counted_service(false, 400).await;
        assert_eq!(titles(&service, "frieren", None).await, ["A"]);
        assert!(service.search_cache.get("frieren::all").is_none());
        // Mientras dura la caché de fallos no se insiste.
        assert!(titles(&service, "frieren", None).await.is_empty());
        assert_eq!(calls.lock().unwrap().len(), 2);
        service.failures = TtlCache::new(1, Duration::ZERO);
        assert_eq!(titles(&service, "frieren", None).await, ["A"]);
        assert_eq!(calls.lock().unwrap().len(), 4);
    }

    #[tokio::test]
    async fn enrichment_takes_the_cover_only_when_asked_and_survives_catalog_errors() {
        let app = Router::new()
            .route(
                "/token",
                post(|| async { Json(json!({"access_token": "token", "expires_in": 7200})) }),
            )
            .route(
                "/games",
                post(|| async { Json(json!([{"name": "Hades", "cover": {"image_id": "abc"}}])) }),
            );
        let url = serve(app).await;
        let service = |igdb: &str| {
            ExternalSearchService::new(CatalogSettings {
                anilist_url: "http://127.0.0.1:9/".into(),
                igdb_base_url: igdb.into(),
                twitch_token_url: format!("{igdb}/token"),
                igdb_client_id: "client".into(),
                igdb_client_secret: "secret".into(),
                ..CatalogSettings::default()
            })
        };
        let enrich = |service: ExternalSearchService, cover| async move {
            service
                .enrichment(
                    "Hades",
                    EntryType::Game,
                    cover,
                    StoredCatalogFields::default(),
                )
                .await
        };
        let with = enrich(service(&url), true).await.unwrap();
        assert_eq!(
            with.cover_image,
            Some(Some(
                "https://images.igdb.com/igdb/image/upload/t_cover_big/abc.jpg".to_owned()
            ))
        );
        // Sin género, id ni portada pedida no hay nada que escribir.
        assert!(enrich(service(&url), false).await.is_none());
        assert!(enrich(service("http://127.0.0.1:9"), true).await.is_none());
    }

    fn found(response: &SearchResponse) -> Vec<String> {
        response
            .results
            .iter()
            .map(|item| item.title.clone())
            .collect()
    }

    fn count(calls: &Queries, provider: &str) -> usize {
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|call| *call == provider)
            .count()
    }

    #[tokio::test]
    async fn simultaneous_searches_of_the_same_key_share_one_query() {
        let (service, calls) = counted_service(false, 200).await;

        let responses = join_all((0..20).map(|_| service.search("Frieren", None))).await;

        assert!(
            responses
                .iter()
                .all(|response| found(response) == ["A", "B"])
        );
        assert_eq!(count(&calls, "anilist"), 1, "una sola consulta a AniList");
        assert_eq!(count(&calls, "igdb"), 1, "una sola consulta a IGDB");
    }

    /// AniList no responde hasta que han llegado dos peticiones: si una clave esperase a la
    /// otra, las dos acabarían en el plazo de la búsqueda y sin resultado.
    async fn barrier_service() -> (ExternalSearchService, Queries) {
        let calls = Queries::default();
        let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(2));
        let app = Router::new().route(
            "/anilist",
            post({
                let calls = calls.clone();
                move || {
                    let (calls, barrier) = (calls.clone(), barrier.clone());
                    async move {
                        calls.lock().unwrap().push("anilist".to_owned());
                        barrier.wait().await;
                        Json(json!({"data": {"Page": {"media": [{"title": {"romaji": "B"}}]}}}))
                    }
                }
            }),
        );
        let url = serve(app).await;
        let service = ExternalSearchService::new(CatalogSettings {
            anilist_url: format!("{url}/anilist"),
            ..CatalogSettings::default()
        });
        (service, calls)
    }

    #[tokio::test]
    async fn different_keys_do_not_wait_for_each_other() {
        let (service, calls) = barrier_service().await;

        let started = std::time::Instant::now();
        let (frieren, dune) = tokio::join!(
            service.search("frieren", Some(EntryType::Anime)),
            service.search("dune", Some(EntryType::Anime)),
        );

        assert_eq!(found(&frieren), ["B"]);
        assert_eq!(found(&dune), ["B"]);
        assert_eq!(count(&calls, "anilist"), 2, "una consulta por clave");
        assert!(
            started.elapsed() < SEARCH_DEADLINE,
            "no se esperan entre sí"
        );
    }

    #[tokio::test]
    async fn a_failed_query_is_shared_instead_of_repeated_by_every_waiter() {
        let (service, calls) = counted_service(false, 400).await;

        let started = std::time::Instant::now();
        let responses = join_all((0..20).map(|_| service.search("frieren", None))).await;

        assert!(responses.iter().all(|response| found(response) == ["A"]));
        assert_eq!(count(&calls, "anilist"), 1);
        assert_eq!(count(&calls, "igdb"), 1);
        assert!(started.elapsed() < SEARCH_DEADLINE);
        assert!(
            service.failures.get("frieren::all").is_some(),
            "el fallo queda apuntado"
        );
    }

    /// Con AniList en pausa por límite no se apunta el fallo: sin la consulta compartida,
    /// cada una de las que esperaban volvería a preguntar.
    #[tokio::test]
    async fn a_limited_anilist_is_asked_once_and_shared_with_every_waiter() {
        let (service, calls) = counted_service(false, 429).await;

        let started = std::time::Instant::now();
        let responses = join_all((0..20).map(|_| service.search("frieren", None))).await;

        assert!(responses.iter().all(|response| found(response) == ["A"]));
        // Los tres intentos de una sola consulta; sin compartirla serían sesenta.
        assert_eq!(count(&calls, "anilist"), 3);
        assert_eq!(count(&calls, "igdb"), 1);
        assert!(started.elapsed() < SEARCH_DEADLINE);
        assert!(service.failures.get("frieren::all").is_none());
        assert!(service.search_cache.get("frieren::all").is_none());
    }

    /// Catálogos que tardan: da tiempo a que lleguen las demás y a cortar la primera.
    async fn slow_service(delay: Duration) -> (ExternalSearchService, Queries) {
        let calls = Queries::default();
        let app = Router::new()
            .route(
                "/anilist",
                post({
                    let calls = calls.clone();
                    move || {
                        let calls = calls.clone();
                        async move {
                            calls.lock().unwrap().push("anilist".to_owned());
                            tokio::time::sleep(delay).await;
                            Json(json!({"data": {
                                "anime": {"media": [{"title": {"romaji": "B"}}]},
                                "Page": {"media": [{"title": {"romaji": "B"}}]}
                            }}))
                        }
                    }
                }),
            )
            .route(
                "/token",
                post(|| async { Json(json!({"access_token": "token", "expires_in": 7200})) }),
            )
            .route(
                "/games",
                post({
                    let calls = calls.clone();
                    move || {
                        let calls = calls.clone();
                        async move {
                            calls.lock().unwrap().push("igdb".to_owned());
                            tokio::time::sleep(delay).await;
                            Json(json!([{"name": "A"}]))
                        }
                    }
                }),
            );
        let url = serve(app).await;
        let service = ExternalSearchService::new(CatalogSettings {
            anilist_url: format!("{url}/anilist"),
            igdb_base_url: url.clone(),
            twitch_token_url: format!("{url}/token"),
            igdb_client_id: "client".into(),
            igdb_client_secret: "secret".into(),
            ..CatalogSettings::default()
        });
        (service, calls)
    }

    #[tokio::test]
    async fn a_cancelled_search_lets_a_waiter_take_over() {
        let (service, calls) = slow_service(Duration::from_millis(300)).await;
        let service = std::sync::Arc::new(service);
        let first = tokio::spawn({
            let service = service.clone();
            async move { service.search("frieren", None).await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        let waiting: Vec<_> = (0..19)
            .map(|_| {
                let service = service.clone();
                tokio::spawn(async move { service.search("frieren", None).await })
            })
            .collect();
        tokio::time::sleep(Duration::from_millis(50)).await;

        first.abort();
        assert!(matches!(first.await, Err(error) if error.is_cancelled()));

        let started = std::time::Instant::now();
        for waiter in waiting {
            assert_eq!(found(&waiter.await.unwrap()), ["A", "B"]);
        }
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "nadie se queda esperando a la cancelada"
        );
        assert_eq!(
            count(&calls, "anilist"),
            2,
            "el relevo consulta una sola vez"
        );
        assert_eq!(count(&calls, "igdb"), 2);
    }

    #[tokio::test]
    async fn simultaneous_playtime_lookups_share_one_query() {
        let times = json!([{"game_id": 1942, "hastily": 185400, "count": 34}]);
        let (service, queries) = playtime_service(times, 0, "client").await;

        let responses = join_all((0..20).map(|_| service.playtime("The Witcher 3"))).await;

        assert!(
            responses
                .iter()
                .all(|response| response.playtime_hours.as_deref() == Some("51.50"))
        );
        assert_eq!(
            queries.lock().unwrap().len(),
            2,
            "una búsqueda y un tiempo para las veinte"
        );
    }
}
