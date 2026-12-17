//! Consultas de catálogo a AniList e IGDB.

use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike};
use reqwest::{Client, StatusCode};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::entry_repository::EntryType;

const SEARCH_TIMEOUT: Duration = Duration::from_secs(5);
const ANILIST_COMBINED: &str = r#"
query ($search: String) {
    anime: Page(perPage: 5) {
        media(search: $search, type: ANIME, sort: SEARCH_MATCH) {
            title { english romaji } seasonYear episodes genres coverImage { large }
        }
    }
    manga: Page(perPage: 5) {
        media(search: $search, type: MANGA, sort: SEARCH_MATCH) {
            title { english romaji } startDate { year } chapters genres coverImage { large }
        }
    }
}"#;
const ANILIST_TYPED: &str = r#"
query ($search: String, $type: MediaType) {
    Page(perPage: 5) {
        media(search: $search, type: $type, sort: SEARCH_MATCH) {
            title { english romaji } seasonYear episodes chapters startDate { year }
            genres coverImage { large }
        }
    }
}"#;

#[derive(Clone, Serialize)]
pub(crate) struct SearchResult {
    pub(crate) title: String,
    pub(crate) year: Option<i64>,
    pub(crate) cover_image: Option<String>,
    #[serde(rename = "type")]
    pub(crate) entry_type: EntryType,
    source: &'static str,
    progress_total: Option<String>,
    pub(crate) slug: Option<String>,
    pub(crate) genres: Vec<String>,
}

pub(crate) struct AniListClient {
    pub(crate) url: String,
}

impl AniListClient {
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
                    let body = response.json::<Value>().await;
                    match body {
                        Ok(body) => return parse_anilist(&body, kind),
                        Err(error) if error.is_timeout() && attempt < 2 => backoff,
                        Err(_) => return None,
                    }
                }
                Ok(response)
                    if attempt < 2
                        && matches!(response.status().as_u16(), 429 | 500 | 502 | 503 | 504) =>
                {
                    let retry_after = response
                        .headers()
                        .get("retry-after")
                        .and_then(|value| value.to_str().ok())
                        .and_then(|value| value.trim().parse::<f64>().ok())
                        .filter(|value| !value.is_nan())
                        .unwrap_or(backoff);
                    let jitter =
                        f64::from(getrandom::u32().unwrap_or_default()) / f64::from(u32::MAX);
                    retry_after.min(120.0).max(backoff) + jitter * 0.5
                }
                Err(error) if attempt < 2 && !error.is_builder() => backoff,
                _ => return None,
            };
            tokio::time::sleep(Duration::from_secs_f64(delay)).await;
        }
        None
    }
}

fn parse_anilist(body: &Value, kind: Option<EntryType>) -> Option<Vec<SearchResult>> {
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
            let title = title
                .get("english")
                .filter(|value| truthy(value))
                .or_else(|| title.get("romaji").filter(|value| truthy(value)));
            results.push(SearchResult {
                title: optional_string(title)?.unwrap_or_else(|| "Sin título".into()),
                year: optional_integer(year)?,
                cover_image: optional_string(cover.get("large"))?,
                entry_type,
                source: "AniList",
                progress_total: item
                    .get(total)
                    .filter(|value| truthy(value))
                    .and_then(decimal_string),
                slug: None,
                genres,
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
    token_url: String,
    pub(crate) client_id: String,
    client_secret: String,
    token: Mutex<Option<(String, Instant, Duration)>>,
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
        let mut token = self.token.lock().await;
        if let Some((token, fetched_at, ttl)) = token.as_ref()
            && now.saturating_duration_since(*fetched_at) < *ttl
        {
            return Some(token.clone());
        }

        // La API de Twitch recibe las credenciales en la query. No propagar
        // errores de reqwest porque pueden incluir esa URL.
        let response = http
            .post(&self.token_url)
            .timeout(Duration::from_secs(10))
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
        *token = Some((access.clone(), now, ttl));
        Some(access)
    }

    pub(crate) async fn search(&self, http: &Client, query: &str) -> Option<Vec<SearchResult>> {
        if self.client_id.is_empty() || self.client_secret.is_empty() {
            return Some(Vec::new());
        }
        let token = self.get_token(http).await?;
        // Se conserva la consulta Apicalypse literal de FastAPI.
        let body = format!(
            "fields name,slug,first_release_date,genres.name,cover.image_id; search \"{query}\"; limit 5; where version_parent = null;"
        );
        let response = http
            .post(&self.games_url)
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
        let data = response.json::<Vec<Value>>().await.ok()?;
        data.iter().map(parse_igdb).collect()
    }
}

fn parse_igdb(item: &Value) -> Option<SearchResult> {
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
        progress_total: None,
        slug: optional_string(item.get("slug"))?,
        genres,
    })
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
