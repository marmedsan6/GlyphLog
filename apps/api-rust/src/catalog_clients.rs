//! Consultas de catálogo a AniList e IGDB.

use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike};
use reqwest::{Client, StatusCode};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::{
    entry_repository::{EntryType, ExternalRef, ExternalSource, ReleaseStatus, Season},
    title_match::normalize_title,
};

const SEARCH_TIMEOUT: Duration = Duration::from_secs(5);
/// Lo más que se espera por un `Retry-After` antes de reintentar.
const MAX_RETRY_WAIT: f64 = 2.0;
/// Tras no conseguir el token de Twitch se pasa este tiempo sin volver a pedirlo.
const TOKEN_RETRY_PAUSE: Duration = Duration::from_secs(60);
const ANILIST_COMBINED: &str = r#"
query ($search: String) {
    anime: Page(perPage: 5) {
        media(search: $search, type: ANIME, sort: SEARCH_MATCH) {
            id status title { english romaji } season seasonYear episodes genres coverImage { large }
        }
    }
    manga: Page(perPage: 5) {
        media(search: $search, type: MANGA, sort: SEARCH_MATCH) {
            id status title { english romaji } startDate { year } chapters genres coverImage { large }
        }
    }
}"#;
const ANILIST_TYPED: &str = r#"
query ($search: String, $type: MediaType) {
    Page(perPage: 5) {
        media(search: $search, type: $type, sort: SEARCH_MATCH) {
            id status title { english romaji } season seasonYear episodes chapters startDate { year }
            genres coverImage { large }
        }
    }
}"#;

#[derive(utoipa::ToSchema, Clone, Serialize)]
#[schema(as = ExternalSearchResult)]
pub(crate) struct SearchResult {
    pub(crate) title: String,
    #[schema(required)]
    pub(crate) year: Option<i64>,
    #[schema(required)]
    pub(crate) cover_image: Option<String>,
    #[serde(rename = "type")]
    pub(crate) entry_type: EntryType,
    #[schema(value_type = crate::openapi::CatalogSource)]
    pub(crate) source: &'static str,
    #[schema(required, pattern = r"^-?[0-9]+(\.[0-9]+)?$")]
    pub(crate) progress_total: Option<String>,
    #[schema(required)]
    pub(crate) slug: Option<String>,
    pub(crate) genres: Vec<String>,
    // Solo anime de AniList; manga y juegos siempre null.
    #[schema(required)]
    pub(crate) season: Option<Season>,
    // Id de AniList, IGDB o Trakt como texto.
    #[schema(required)]
    pub(crate) external_id: Option<String>,
    #[serde(skip)]
    pub(crate) release_status: Option<ReleaseStatus>,
    /// El otro nombre de la obra: el japonés en AniList y el original en Trakt.
    #[serde(skip)]
    pub(crate) original_title: Option<String>,
}

impl SearchResult {
    pub(crate) fn external_ref(&self) -> Option<ExternalRef> {
        let source = match self.source {
            "AniList" => ExternalSource::AniList,
            "IGDB" => ExternalSource::Igdb,
            "Trakt" => ExternalSource::Trakt,
            _ => return None,
        };
        Some(ExternalRef {
            source,
            id: self.external_id.clone()?,
        })
    }
}

pub(crate) struct AniListClient {
    pub(crate) url: String,
    /// Hasta cuándo ha pedido AniList que no se le pregunte.
    pub(crate) limited_until: std::sync::Mutex<Option<Instant>>,
}

fn release_status(value: &str) -> Option<ReleaseStatus> {
    match value {
        "FINISHED" | "CANCELLED" => Some(ReleaseStatus::Finished),
        "RELEASING" | "HIATUS" | "NOT_YET_RELEASED" => Some(ReleaseStatus::Ongoing),
        _ => None,
    }
}

impl AniListClient {
    /// Lo que queda de la pausa que ha pedido AniList con un 429.
    pub(crate) fn limit_wait(&self) -> Option<Duration> {
        let until = *self
            .limited_until
            .lock()
            .expect("lock del límite de AniList");
        until?
            .checked_duration_since(Instant::now())
            .filter(|wait| !wait.is_zero())
    }

    fn limit_until(&self, until: Option<Instant>) {
        *self
            .limited_until
            .lock()
            .expect("lock del límite de AniList") = until;
    }

    pub(crate) async fn release(
        &self,
        http: &Client,
        kind: EntryType,
        id: &str,
    ) -> Option<ReleaseStatus> {
        let id = id.parse::<i32>().ok()?;
        let body = http.post(&self.url)
            .timeout(Duration::from_secs(2))
            .json(&json!({
                "query": "query ($id: Int!, $type: MediaType!) { Media(id: $id, type: $type) { status } }",
                "variables": {"id": id, "type": kind.as_str().to_ascii_uppercase()}
            }))
            .send().await.ok()?.error_for_status().ok()?.json::<Value>().await.ok()?;
        release_status(body["data"]["Media"]["status"].as_str()?)
    }

    pub(crate) async fn search(
        &self,
        http: &Client,
        query: &str,
        kind: Option<EntryType>,
    ) -> Option<Vec<SearchResult>> {
        let (document, variables) = match kind {
            Some(kind) => (
                ANILIST_TYPED,
                json!({"search": query, "type": kind.as_str().to_ascii_uppercase()}),
            ),
            None => (ANILIST_COMBINED, json!({"search": query})),
        };
        let request = json!({"query": document, "variables": variables});
        parse_anilist(&self.request(http, request).await?, kind)
    }

    /// Hasta 50 obras por su id de AniList o de MyAnimeList, con el id pedido. `None` si
    /// AniList no contesta.
    pub(crate) async fn batch(
        &self,
        http: &Client,
        kind: EntryType,
        ids: &[i64],
        mal: bool,
    ) -> Option<Vec<(i64, SearchResult)>> {
        let filter = if mal { "idMal_in" } else { "id_in" };
        let query = format!(
            "query ($ids: [Int], $type: MediaType) {{ Page(perPage: 50) {{ media(type: $type, {filter}: $ids) {{ id idMal status title {{ english romaji }} season seasonYear startDate {{ year }} episodes chapters genres coverImage {{ large }} }} }} }}"
        );
        let variables = json!({"ids": ids, "type": kind.as_str().to_ascii_uppercase()});
        let body = self
            .request(http, json!({"query": query, "variables": variables}))
            .await?;
        let media = body["data"]["Page"]["media"].as_array()?;
        let id = if mal { "idMal" } else { "id" };
        let works = media.iter().filter_map(|row| {
            let item =
                parse_anilist(&json!({"data":{"Page":{"media":[row]}}}), Some(kind))?.pop()?;
            Some((row[id].as_i64()?, item))
        });
        Some(works.collect())
    }
    async fn request(&self, http: &Client, request: Value) -> Option<Value> {
        // Insistir durante la pausa puede acabar en un bloqueo de la IP.
        if self.limit_wait().is_some() {
            return None;
        }
        for attempt in 0..3 {
            let backoff = 0.5 * f64::from(1 << attempt);
            let delay = match http
                .post(&self.url)
                .timeout(SEARCH_TIMEOUT)
                .json(&request)
                .send()
                .await
            {
                Ok(response) if response.status() == StatusCode::OK => {
                    self.limit_until(None);
                    let body = response.json::<Value>().await;
                    match body {
                        Ok(body) => return Some(body),
                        Err(error) if error.is_timeout() && attempt < 2 => backoff,
                        Err(_) => return None,
                    }
                }
                Ok(response) if response.status() == StatusCode::TOO_MANY_REQUESTS => {
                    // Sin `Retry-After`, el minuto que documenta AniList.
                    let asked = retry_after(&response).unwrap_or(60.0);
                    self.limit_until(Some(Instant::now() + Duration::from_secs_f64(asked)));
                    // Alguien está esperando la respuesta: si el catálogo pide una pausa
                    // larga se da por fallido, sin insistir antes de tiempo.
                    let asked = retry_after(&response).unwrap_or(backoff);
                    if attempt == 2 || asked > MAX_RETRY_WAIT {
                        return None;
                    }
                    pause(asked, backoff)
                }
                Ok(response)
                    if attempt < 2
                        && matches!(response.status().as_u16(), 500 | 502 | 503 | 504) =>
                {
                    let asked = retry_after(&response).unwrap_or(backoff);
                    if asked > MAX_RETRY_WAIT {
                        return None;
                    }
                    pause(asked, backoff)
                }
                Err(error) if attempt < 2 && !error.is_builder() => backoff,
                _ => return None,
            };
            tokio::time::sleep(Duration::from_secs_f64(delay)).await;
        }
        None
    }
}

/// Segundos de `Retry-After`, acotados: un valor absurdo no puede reventar la pausa.
fn retry_after(response: &reqwest::Response) -> Option<f64> {
    response
        .headers()
        .get("retry-after")?
        .to_str()
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|value| !value.is_nan())
        .map(|value| value.clamp(0.0, 3600.0))
}

fn pause(asked: f64, backoff: f64) -> f64 {
    let jitter = f64::from(getrandom::u32().unwrap_or_default()) / f64::from(u32::MAX);
    asked.max(backoff) + jitter * 0.5
}

pub(crate) fn parse_anilist(body: &Value, kind: Option<EntryType>) -> Option<Vec<SearchResult>> {
    let body = body.as_object()?;
    if body.contains_key("errors") && !body.contains_key("data") {
        return None;
    }
    let Some(data) = body.get("data").and_then(Value::as_object) else {
        return Some(Vec::new());
    };
    let pages = match kind {
        Some(kind) => [("Page", kind)].as_slice().to_vec(),
        None => vec![("anime", EntryType::Anime), ("manga", EntryType::Manga)],
    };
    let mut results = Vec::new();
    for (name, entry_type) in pages {
        let Some(page) = data.get(name) else {
            continue;
        };
        let Some(items) = page.as_object()?.get("media") else {
            continue;
        };
        for item in items.as_array()? {
            let item = item.as_object()?;
            // Un bloque nulo o un ítem inválido descarta toda la respuesta de AniList.
            let title = item
                .get("title")
                .map(Value::as_object)
                .unwrap_or_else(|| Some(empty_object()))?;
            let cover = item
                .get("coverImage")
                .map(Value::as_object)
                .unwrap_or_else(|| Some(empty_object()))?;
            let year = if entry_type == EntryType::Anime {
                item.get("seasonYear")
            } else {
                match item.get("startDate").filter(|value| truthy(value)) {
                    Some(date) => date.as_object()?.get("year"),
                    None => None,
                }
            };
            let total = if entry_type == EntryType::Anime {
                "episodes"
            } else {
                "chapters"
            };
            let genres = match item.get("genres").filter(|value| truthy(value)) {
                Some(genres) => serde_json::from_value(genres.clone()).ok()?,
                None => Vec::new(),
            };
            let original_title = optional_string(title.get("romaji"))?;
            let title = title
                .get("english")
                .filter(|value| truthy(value))
                .or_else(|| title.get("romaji").filter(|value| truthy(value)));
            let season = if entry_type == EntryType::Anime {
                item.get("season")
                    .and_then(Value::as_str)
                    .and_then(|season| Season::parse(&season.to_ascii_lowercase()))
            } else {
                None
            };
            results.push(SearchResult {
                title: optional_string(title)?.unwrap_or_else(|| "Sin título".into()),
                year: optional_integer(year)?,
                cover_image: optional_string(cover.get("large"))?,
                entry_type,
                source: "AniList",
                release_status: item
                    .get("status")
                    .and_then(Value::as_str)
                    .and_then(release_status),
                progress_total: item
                    .get(total)
                    .filter(|value| truthy(value))
                    .and_then(decimal_string),
                slug: None,
                genres,
                season,
                external_id: external_id(item.get("id")),
                original_title,
            });
        }
    }
    Some(results)
}

fn empty_object() -> &'static serde_json::Map<String, Value> {
    static EMPTY: std::sync::LazyLock<serde_json::Map<String, Value>> =
        std::sync::LazyLock::new(serde_json::Map::new);
    &EMPTY
}

pub(crate) struct IgdbClient {
    pub(crate) games_url: String,
    pub(crate) time_to_beats_url: String,
    token_url: String,
    pub(crate) client_id: String,
    client_secret: String,
    token: Mutex<TokenState>,
}

#[derive(Default)]
struct TokenState {
    cached: Option<(String, Instant, Duration)>,
    /// Cuándo falló la última petición del token.
    failed: Option<Instant>,
}

impl IgdbClient {
    pub(crate) fn new(
        base: &str,
        token_url: String,
        client_id: String,
        client_secret: String,
    ) -> Self {
        Self {
            games_url: format!("{}/games", base.trim_end_matches('/')),
            time_to_beats_url: format!("{}/game_time_to_beats", base.trim_end_matches('/')),
            token_url,
            client_id,
            client_secret,
            token: Mutex::default(),
        }
    }

    pub(crate) fn has_credentials(&self) -> bool {
        !self.client_id.is_empty() && !self.client_secret.is_empty()
    }

    pub(crate) async fn get_token(&self, http: &Client) -> Option<String> {
        let now = Instant::now();
        let mut state = self.token.lock().await;
        if let Some((token, fetched_at, ttl)) = state.cached.as_ref()
            && now.saturating_duration_since(*fetched_at) < *ttl
        {
            return Some(token.clone());
        }
        // Las búsquedas que esperaban este cerrojo no repiten, una a una, la petición fallida.
        if state
            .failed
            .is_some_and(|failed| failed.elapsed() < TOKEN_RETRY_PAUSE)
        {
            return None;
        }
        let Some((access, ttl)) = self.request_token(http).await else {
            state.failed = Some(Instant::now());
            return None;
        };
        state.failed = None;
        state.cached = Some((access.clone(), now, ttl));
        Some(access)
    }

    async fn request_token(&self, http: &Client) -> Option<(String, Duration)> {
        // La API de Twitch recibe las credenciales en la query. No propagar
        // errores de reqwest porque pueden incluir esa URL.
        let response = http
            .post(&self.token_url)
            // Menor que el plazo total de la búsqueda: el fallo llega a quedar apuntado.
            .timeout(SEARCH_TIMEOUT)
            .query(&[
                ("client_id", self.client_id.as_str()),
                ("client_secret", self.client_secret.as_str()),
                ("grant_type", "client_credentials"),
            ])
            .send()
            .await
            .ok()?;
        if response.status() != StatusCode::OK {
            return None;
        }
        let body = response.json::<Value>().await.ok()?;
        let access = body["access_token"].as_str()?.to_owned();
        if access.is_empty() {
            return None;
        }
        let expires = match body.get("expires_in") {
            Some(value) => integer(value)?,
            None => 0,
        };
        let ttl = Duration::from_secs(expires.saturating_sub(3600).max(0) as u64);
        Some((access, ttl))
    }

    pub(crate) async fn search(&self, http: &Client, query: &str) -> Option<Vec<SearchResult>> {
        if self.client_id.is_empty() || self.client_secret.is_empty() {
            return Some(Vec::new());
        }
        let body = format!(
            "fields name,slug,first_release_date,genres.name,cover.image_id,total_rating_count; search \"{query}\"; limit 5; where version_parent = null;"
        );
        let mut data = self.query(http, &self.games_url, body).await?;
        prefer_known_homonyms(&mut data);
        data.iter().map(parse_igdb).collect()
    }

    /// Horas para llegar a los créditos (`hastily`) del juego con el mismo título. `None` es
    /// un fallo de IGDB; `Some(None)`, que no hay un dato fiable: ante un título distinto es
    /// preferible no dar ningún número a dar el de otro juego. IGDB tiene homónimos (versiones
    /// de aficionados, sobre todo): entre ellos vale el que más jugadores han cronometrado.
    pub(crate) async fn playtime(&self, http: &Client, title: &str) -> Option<Option<String>> {
        let wanted = normalize_title(title);
        let ids: Vec<String> = self
            .search(http, title)
            .await?
            .into_iter()
            .filter(|game| normalize_title(&game.title) == wanted)
            .filter_map(|game| game.external_id)
            .collect();
        if ids.is_empty() {
            return Some(None);
        }
        let body = format!("fields hastily,count; where game_id = ({});", ids.join(","));
        let data = self.query(http, &self.time_to_beats_url, body).await?;
        Some(
            data.iter()
                .filter_map(|times| {
                    let seconds = times["hastily"].as_u64().filter(|seconds| *seconds > 0)?;
                    Some((times["count"].as_u64().unwrap_or(0), seconds))
                })
                .max_by_key(|(count, _)| *count)
                .map(|(_, seconds)| format!("{:.2}", seconds as f64 / 3600.0)),
        )
    }

    pub(crate) async fn query(&self, http: &Client, url: &str, body: String) -> Option<Vec<Value>> {
        let token = self.get_token(http).await?;
        let response = http
            .post(url)
            .timeout(SEARCH_TIMEOUT)
            .header("Client-ID", &self.client_id)
            .bearer_auth(token)
            .header("Accept", "application/json")
            .body(body)
            .send()
            .await
            .ok()?;
        if response.status() != StatusCode::OK {
            return None;
        }
        response.json().await.ok()
    }
}

/// IGDB puede listar un juego de aficionados antes que el original del mismo nombre. Entre
/// títulos iguales va primero el más valorado; el resto del orden no cambia.
fn prefer_known_homonyms(games: &mut [Value]) {
    let votes = |game: &Value| game["total_rating_count"].as_u64().unwrap_or(0);
    let title = |game: &Value| game["name"].as_str().map(normalize_title);
    for first in 0..games.len() {
        for other in first + 1..games.len() {
            if title(&games[first]) == title(&games[other])
                && votes(&games[other]) > votes(&games[first])
            {
                games.swap(first, other);
            }
        }
    }
}

pub(crate) fn parse_igdb(item: &Value) -> Option<SearchResult> {
    let item = item.as_object()?;
    let title = item.get("name").filter(|value| truthy(value));
    let mut genres = Vec::new();
    if let Some(fields) = item.get("genres") {
        for genre in fields.as_array()? {
            if let Some(name) = genre.as_object()?.get("name").filter(|value| truthy(value)) {
                genres.push(name.as_str()?.to_owned());
            }
        }
    }
    let image_id = match item.get("cover").filter(|value| truthy(value)) {
        Some(cover) => cover
            .as_object()?
            .get("image_id")
            .filter(|value| truthy(value)),
        None => None,
    };
    let year = item.get("first_release_date").and_then(|value| {
        let seconds = value
            .as_f64()
            .or_else(|| value.as_bool().map(|b| f64::from(u8::from(b))))?;
        if seconds == 0.0 {
            return None;
        }
        let year = DateTime::from_timestamp(seconds.floor() as i64, 0)?.year();
        (1..=9999).contains(&year).then_some(i64::from(year))
    });
    let cover_image = image_id.map(|id| {
        let id = id.as_str().map_or_else(|| id.to_string(), str::to_owned);
        format!("https://images.igdb.com/igdb/image/upload/t_cover_big/{id}.jpg")
    });
    Some(SearchResult {
        title: optional_string(title)?.unwrap_or_else(|| "Sin título".into()),
        year,
        cover_image,
        entry_type: EntryType::Game,
        source: "IGDB",
        release_status: None,
        original_title: None,
        progress_total: None,
        slug: optional_string(item.get("slug"))?,
        genres,
        season: None,
        external_id: external_id(item.get("id")),
    })
}

fn external_id(value: Option<&Value>) -> Option<String> {
    // Un id ausente o con otro formato no invalida el resultado: solo se queda sin id.
    value.and_then(Value::as_u64).map(|id| id.to_string())
}

fn optional_string(value: Option<&Value>) -> Option<Option<String>> {
    match value {
        None | Some(Value::Null) => Some(None),
        Some(value) => Some(Some(value.as_str()?.to_owned())),
    }
}

fn integer(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str()?.trim().parse().ok())
        .or_else(|| {
            value.as_bool().map(i64::from).or_else(|| {
                let number = value.as_f64()?;
                (number.fract() == 0.0).then_some(number as i64)
            })
        })
}

fn optional_integer(value: Option<&Value>) -> Option<Option<i64>> {
    match value {
        None | Some(Value::Null) => Some(None),
        Some(value) => Some(Some(integer(value)?)),
    }
}

fn decimal_string(value: &Value) -> Option<String> {
    use std::str::FromStr;
    let text = match value {
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.trim().to_owned(),
        _ => return None,
    };
    rust_decimal::Decimal::from_str(&text)
        .ok()
        .map(|value| value.to_string())
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_f64() != Some(0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        Value::Object(value) => !value.is_empty(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex as StdMutex};

    use axum::{Json, Router, routing::post};
    use regex::Regex;

    use super::*;
    use crate::entry_repository::Season;

    type Requests = Arc<StdMutex<Vec<Value>>>;

    async fn serve(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        url
    }

    #[test]
    fn release_maps_the_known_anilist_states() {
        for status in ["FINISHED", "CANCELLED"] {
            assert_eq!(release_status(status), Some(ReleaseStatus::Finished));
        }
        for status in ["RELEASING", "HIATUS", "NOT_YET_RELEASED"] {
            assert_eq!(release_status(status), Some(ReleaseStatus::Ongoing));
        }
        assert_eq!(release_status("UNKNOWN"), None);
    }

    async fn anilist(body: Value) -> (AniListClient, Requests) {
        let requests = Requests::default();
        let app = Router::new().route(
            "/",
            post({
                let requests = requests.clone();
                move |Json(request): Json<Value>| async move {
                    requests.lock().unwrap().push(request);
                    Json(body)
                }
            }),
        );
        (
            AniListClient {
                url: serve(app).await,
                limited_until: Default::default(),
            },
            requests,
        )
    }

    fn asks_for(document: &str, field: &str) -> bool {
        Regex::new(&format!(r"\b{field}\b"))
            .unwrap()
            .is_match(document)
    }

    #[tokio::test]
    async fn anilist_anime_results_carry_lowercase_season_and_text_id() {
        let (client, requests) = anilist(json!({"data": {"Page": {"media": [
            {"id": 154587, "title": {"english": "Frieren", "romaji": "Sousou no Frieren"},
             "season": "FALL", "seasonYear": 2023, "episodes": 28, "genres": ["Adventure"],
             "coverImage": {"large": "https://example.com/frieren.jpg"}},
            {"id": 21, "title": {"english": null, "romaji": "One Piece"},
             "seasonYear": 1999, "episodes": null, "genres": []}
        ]}}}))
        .await;

        let results = client
            .search(&Client::new(), "frieren", Some(EntryType::Anime))
            .await
            .unwrap();

        assert_eq!(results[0].season, Some(Season::Fall));
        assert_eq!(results[0].external_id.as_deref(), Some("154587"));
        assert_eq!(results[1].season, None);
        assert_eq!(results[1].external_id.as_deref(), Some("21"));
        let serialized = serde_json::to_value(&results).unwrap();
        assert_eq!(serialized[0]["season"], "fall");
        assert_eq!(serialized[0]["external_id"], "154587");
        assert_eq!(serialized[0]["source"], "AniList");
        assert!(serialized[1]["season"].is_null());

        let document = requests.lock().unwrap()[0]["query"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(asks_for(&document, "status"), "{document}");
        assert!(asks_for(&document, "season"), "{document}");
        assert!(asks_for(&document, "id"), "{document}");
    }

    #[tokio::test]
    async fn anilist_combined_search_only_gives_season_to_anime() {
        let (client, requests) = anilist(json!({"data": {
            "anime": {"media": [{"id": 1, "title": {"romaji": "Monster"}, "season": "SPRING",
                                 "seasonYear": 2004, "genres": []}]},
            "manga": {"media": [{"id": 30001, "title": {"romaji": "Monster"}, "season": "FALL",
                                 "startDate": {"year": 1994}, "genres": []}]}
        }}))
        .await;

        let results = client
            .search(&Client::new(), "monster", None)
            .await
            .unwrap();

        assert_eq!(results[0].entry_type, EntryType::Anime);
        assert_eq!(results[0].season, Some(Season::Spring));
        assert_eq!(results[1].entry_type, EntryType::Manga);
        assert_eq!(results[1].season, None);
        assert_eq!(results[1].external_id.as_deref(), Some("30001"));
        let document = requests.lock().unwrap()[0]["query"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(asks_for(&document, "status"), "{document}");
        assert!(asks_for(&document, "season"), "{document}");
        assert!(asks_for(&document, "id"), "{document}");
    }

    #[tokio::test]
    async fn anilist_unknown_or_missing_season_is_null() {
        let (client, _) = anilist(json!({"data": {"Page": {"media": [
            {"id": 2, "title": {"romaji": "A"}, "season": "MONSOON", "genres": []},
            {"title": {"romaji": "B"}, "season": null, "genres": []}
        ]}}}))
        .await;

        let results = client
            .search(&Client::new(), "a", Some(EntryType::Anime))
            .await
            .unwrap();

        assert_eq!(results[0].season, None);
        assert_eq!(results[1].season, None);
        assert_eq!(results[1].external_id, None);
    }

    #[test]
    fn the_best_known_of_several_homonyms_goes_first() {
        let mut games = vec![
            json!({"id": 1, "name": "Hollow Knight"}),
            json!({"id": 2, "name": "Hollow Knight: Silksong", "total_rating_count": 900}),
            json!({"id": 3, "name": "Hollow Knight", "total_rating_count": 2}),
            json!({"id": 4, "name": "Hollow Knight", "total_rating_count": 1500}),
        ];
        prefer_known_homonyms(&mut games);
        let ids: Vec<_> = games
            .iter()
            .map(|game| game["id"].as_u64().unwrap())
            .collect();
        assert_eq!(ids, [4, 2, 3, 1]);
    }

    #[tokio::test]
    async fn igdb_results_carry_text_id_and_no_season() {
        let app = Router::new()
            .route(
                "/token",
                post(|| async { Json(json!({"access_token": "token", "expires_in": 7200})) }),
            )
            .route(
                "/games",
                post(|| async {
                    Json(json!([
                        {"id": 1942, "name": "The Witcher 3", "slug": "the-witcher-3",
                         "genres": [{"name": "Role-playing (RPG)"}]},
                        {"name": "Sin id"}
                    ]))
                }),
            );
        let base = serve(app).await;
        let client = IgdbClient::new(
            &base,
            format!("{base}/token"),
            "client".into(),
            "secret".into(),
        );

        let results = client.search(&Client::new(), "witcher").await.unwrap();

        assert_eq!(results[0].external_id.as_deref(), Some("1942"));
        assert_eq!(results[0].season, None);
        assert_eq!(results[1].external_id, None);
        let serialized = serde_json::to_value(&results).unwrap();
        assert_eq!(serialized[0]["external_id"], "1942");
        assert!(serialized[0]["season"].is_null());
        assert_eq!(serialized[0]["source"], "IGDB");
    }

    /// AniList que responde con los estados indicados, en orden, y repite el último.
    async fn anilist_status(
        responses: Vec<(u16, Option<&'static str>)>,
    ) -> (AniListClient, Arc<StdMutex<usize>>) {
        let hits = Arc::new(StdMutex::new(0));
        let app = Router::new().route(
            "/",
            post({
                let hits = hits.clone();
                move || async move {
                    let mut hits = hits.lock().unwrap();
                    let (status, retry_after) = responses[(*hits).min(responses.len() - 1)];
                    *hits += 1;
                    let mut headers = axum::http::HeaderMap::new();
                    if let Some(seconds) = retry_after {
                        headers.insert("retry-after", seconds.parse().unwrap());
                    }
                    (
                        axum::http::StatusCode::from_u16(status).unwrap(),
                        headers,
                        Json(json!({"data": {"Page": {"media": [{"title": {"romaji": "A"}}]}}})),
                    )
                }
            }),
        );
        let url = serve(app).await;
        (
            AniListClient {
                url,
                limited_until: Default::default(),
            },
            hits,
        )
    }

    #[tokio::test]
    async fn anilist_retries_saturation_waiting_what_it_asks_and_then_gives_up() {
        let (client, hits) = anilist_status(vec![(429, Some("1")), (200, None)]).await;
        let start = Instant::now();
        let results = client
            .search(&Client::new(), "a", Some(EntryType::Anime))
            .await;
        assert_eq!(results.map(|results| results.len()), Some(1));
        assert_eq!(*hits.lock().unwrap(), 2);
        assert!(
            start.elapsed() >= Duration::from_secs(1),
            "respeta Retry-After"
        );

        let (client, hits) = anilist_status(vec![(429, Some("60")), (200, None)]).await;
        let start = Instant::now();
        let results = client
            .search(&Client::new(), "a", Some(EntryType::Anime))
            .await;
        assert!(
            results.is_none(),
            "no espera un minuto dentro de la petición"
        );
        assert_eq!(*hits.lock().unwrap(), 1);
        assert!(start.elapsed() < Duration::from_secs(2));

        for (status, attempts) in [(429, 3), (400, 1)] {
            let (client, hits) = anilist_status(vec![(status, None)]).await;
            let results = client
                .search(&Client::new(), "a", Some(EntryType::Anime))
                .await;
            assert!(results.is_none(), "{status}");
            assert_eq!(*hits.lock().unwrap(), attempts, "{status}");
        }
    }

    #[tokio::test]
    async fn anilist_errors_are_a_failure_and_not_an_empty_result() {
        let (client, _) = anilist(json!({"errors": [{"message": "Too complex"}]})).await;
        assert!(client.search(&Client::new(), "a", None).await.is_none());
        let unreachable = AniListClient {
            url: "http://127.0.0.1:9/".into(),
            limited_until: Default::default(),
        };
        assert!(
            unreachable
                .search(&Client::new(), "a", None)
                .await
                .is_none()
        );
    }

    #[tokio::test]
    async fn catalog_results_carry_title_year_cover_genres_and_total() {
        let (client, _) = anilist(json!({"data": {
            "anime": {"media": [{"title": {"english": "Frieren", "romaji": "Sousou no Frieren"},
                "seasonYear": 2023, "episodes": 28, "genres": ["Drama"],
                "coverImage": {"large": "https://s4.anilist.co/f.jpg"}}]},
            "manga": {"media": [{"title": {"english": null, "romaji": "Berserk"},
                "startDate": {"year": 1989}, "chapters": null}]}
        }}))
        .await;
        let anilist = client.search(&Client::new(), "x", None).await.unwrap();
        let app = Router::new()
            .route(
                "/token",
                post(|| async { Json(json!({"access_token": "token", "expires_in": 7200})) }),
            )
            .route(
                "/games",
                post(|| async {
                    Json(
                        json!([{"name": "Hades", "slug": "hades", "first_release_date": 1600000000,
                                 "genres": [{"name": "Indie"}], "cover": {"image_id": "abc"}}]),
                    )
                }),
            );
        let base = serve(app).await;
        let igdb = IgdbClient::new(&base, format!("{base}/token"), "c".into(), "s".into())
            .search(&Client::new(), "hades")
            .await
            .unwrap();
        let results = serde_json::to_value([anilist, igdb].concat()).unwrap();
        let fields = ["title", "year", "cover_image", "genres", "progress_total"];
        let summary: Vec<Value> = results
            .as_array()
            .unwrap()
            .iter()
            .map(|result| fields.iter().map(|field| result[*field].clone()).collect())
            .collect();
        assert_eq!(
            summary,
            [
                json!([
                    "Frieren",
                    2023,
                    "https://s4.anilist.co/f.jpg",
                    ["Drama"],
                    "28"
                ]),
                json!(["Berserk", 1989, null, [], null]),
                json!([
                    "Hades",
                    2020,
                    "https://images.igdb.com/igdb/image/upload/t_cover_big/abc.jpg",
                    ["Indie"],
                    null
                ]),
            ]
        );
    }

    #[tokio::test]
    async fn igdb_without_credentials_is_empty_and_its_errors_are_a_failure() {
        let without = IgdbClient::new(
            "http://127.0.0.1:9",
            "http://127.0.0.1:9/token".into(),
            String::new(),
            String::new(),
        );
        let results = without.search(&Client::new(), "a").await;
        assert_eq!(results.map(|results| results.len()), Some(0));
        let unreachable = IgdbClient::new(
            "http://127.0.0.1:9",
            "http://127.0.0.1:9/token".into(),
            "c".into(),
            "s".into(),
        );
        assert!(unreachable.search(&Client::new(), "a").await.is_none());
    }

    #[tokio::test]
    async fn a_failed_token_request_is_not_repeated_for_a_minute() {
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let app = Router::new().route(
            "/token",
            post({
                let hits = hits.clone();
                move || {
                    hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    async { StatusCode::SERVICE_UNAVAILABLE }
                }
            }),
        );
        let url = serve(app).await;
        let igdb = IgdbClient::new(&url, format!("{url}/token"), "id".into(), "secret".into());
        let http = Client::new();

        let (first, second, third) = tokio::join!(
            igdb.get_token(&http),
            igdb.get_token(&http),
            igdb.get_token(&http),
        );

        assert!(first.is_none() && second.is_none() && third.is_none());
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        // Pasado el minuto se vuelve a intentar.
        igdb.token.lock().await.failed = Instant::now().checked_sub(TOKEN_RETRY_PAUSE);
        assert!(igdb.get_token(&http).await.is_none());
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    /// Un catálogo que no contesta ni con reintentos no alarga la búsqueda.
    #[tokio::test]
    async fn a_search_has_a_total_deadline() {
        let app = Router::new().route("/", post(std::future::pending::<()>));
        let catalog = crate::external_search::ExternalSearchService::new(
            crate::external_search::CatalogSettings {
                anilist_url: serve(app).await,
                ..Default::default()
            },
        );
        let start = Instant::now();

        let response = catalog.search("Lenta", Some(EntryType::Anime)).await;

        assert!(
            start.elapsed() < Duration::from_secs(8),
            "{:?}",
            start.elapsed()
        );
        assert_eq!(
            serde_json::to_value(response).unwrap()["results"],
            json!([])
        );
    }
}
