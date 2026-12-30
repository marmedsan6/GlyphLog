//! Acceso a YouTube Data API v3 y transcripciones por vídeo.

use std::{collections::HashMap, env, sync::LazyLock, time::Duration};

use chrono::{Days, Utc};
use regex::Regex;
use reqwest::{Client, StatusCode, Url, header};
use serde_json::Value;

use crate::{error::ApiError, youtube_transcript};

const API_BASE: &str = "https://youtube.googleapis.com/youtube/v3/";
const WATCH_BASE: &str = "https://www.youtube.com/";
pub(crate) const ANALYSIS_ERROR: &str = "Error al analizar canales de YouTube. Verifica que las URLs sean válidas e inténtalo de nuevo.";

#[derive(Clone)]
pub(crate) struct Video {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) description: String,
}

pub(crate) struct YoutubeClient {
    api_base: Url,
    watch_base: Url,
    api_key: String,
    data_timeout: Duration,
    transcript_timeout: Duration,
    http: Client,
    video_cache: HashMap<String, Vec<Video>>,
}

impl YoutubeClient {
    pub(crate) fn from_env() -> Result<Self, ApiError> {
        let api_key = env::var("YOUTUBE_API_KEY").unwrap_or_default();
        if api_key.is_empty() {
            return Err(ApiError::Unavailable(concat!(
                "YouTube discovery no está disponible en este momento. ",
                "Configure YOUTUBE_API_KEY para habilitar esta funcionalidad."
            )));
        }
        Ok(Self {
            api_base: base_url("YOUTUBE_DATA_API_BASE_URL", API_BASE)?,
            watch_base: base_url("YOUTUBE_TRANSCRIPT_BASE_URL", WATCH_BASE)?,
            api_key,
            data_timeout: timeout("GLYPHLOG_YOUTUBE_DATA_TIMEOUT_MS", 60_000)?,
            transcript_timeout: timeout("GLYPHLOG_YOUTUBE_TRANSCRIPT_TIMEOUT_MS", 15_000)?,
            http: Client::builder()
                .retry(reqwest::retry::never())
                .build()
                .map_err(|_| ApiError::Internal)?,
            // Solo se guardan búsquedas de vídeos de esta petición, como en FastAPI.
            video_cache: HashMap::new(),
        })
    }

    pub(crate) async fn channel_id(&self, url: &str) -> Result<Option<String>, ApiError> {
        static CHANNEL: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"/channel/([a-zA-Z0-9_-]+)").unwrap());
        static HANDLE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"/@([a-zA-Z0-9_.-]+)").unwrap());
        static LEGACY: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"/(c|user)/([a-zA-Z0-9_.-]+)").unwrap());
        if let Some(matches) = CHANNEL.captures(url) {
            return Ok(Some(matches[1].to_owned()));
        }
        // `search` cuesta 100 unidades. Un handle o un `/user/` que `channels` no encuentra
        // no existe; un `/c/` es un nombre personalizado que solo se puede buscar.
        let (param, name, search) = if let Some(matches) = HANDLE.captures(url) {
            let name = matches.get(1).expect("grupo del handle").as_str();
            ("forHandle", name, false)
        } else if let Some(matches) = LEGACY.captures(url) {
            let name = matches.get(2).expect("grupo del nombre").as_str();
            ("forUsername", name, &matches[1] == "c")
        } else {
            return Ok(None);
        };
        let items = self
            .items("channels", &[("part", "id"), (param, name)])
            .await?;
        if let Some(item) = items.first() {
            return Ok(Some(required_string(&item["id"])?));
        }
        if !search {
            return Ok(None);
        }
        let items = self
            .items(
                "search",
                &[
                    ("part", "snippet"),
                    ("q", name),
                    ("type", "channel"),
                    ("maxResults", "1"),
                ],
            )
            .await?;
        items
            .first()
            .map(|item| required_string(&item["id"]["channelId"]))
            .transpose()
    }

    pub(crate) async fn channel_title(&self, channel_id: &str) -> Result<Option<String>, ApiError> {
        let items = self
            .items(
                "channels",
                &[("part", "snippet,statistics"), ("id", channel_id)],
            )
            .await?;
        items
            .first()
            .map(|item| {
                if !item["statistics"].is_object()
                    || item.get("id").is_none()
                    || item["snippet"].get("description").is_none()
                {
                    return Err(analysis_error());
                }
                required_string(&item["snippet"]["title"])
            })
            .transpose()
    }

    pub(crate) async fn recent_videos(&mut self, channel_id: &str) -> Result<Vec<Video>, ApiError> {
        if let Some(cached) = self.video_cache.get(channel_id) {
            return Ok(cached.clone());
        }
        let cutoff = (Utc::now() - Days::new(180))
            .format("%Y-%m-%dT%H:%M:%S%.6fZ")
            .to_string();
        let Some(items) = self
            .request(
                "search",
                &[
                    ("part", "id,snippet"),
                    ("channelId", channel_id),
                    ("type", "video"),
                    ("order", "date"),
                    ("maxResults", "20"),
                    ("publishedAfter", &cutoff),
                ],
            )
            .await?
        else {
            return Ok(Vec::new());
        };
        let videos = read_items(items)?
            .into_iter()
            .map(|item| {
                let snippet = &item["snippet"];
                if snippet.get("publishedAt").is_none() || snippet.get("channelTitle").is_none() {
                    return Err(analysis_error());
                }
                Ok(Video {
                    id: required_string(&item["id"]["videoId"])?,
                    title: required_string(&snippet["title"])?,
                    description: required_string(&snippet["description"])?,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.video_cache
            .insert(channel_id.to_owned(), videos.clone());
        Ok(videos)
    }

    pub(crate) async fn transcript(&self, video_id: &str) -> Option<String> {
        youtube_transcript::fetch(
            &self.http,
            &self.watch_base,
            video_id,
            self.transcript_timeout,
        )
        .await
    }

    async fn items(&self, path: &str, query: &[(&str, &str)]) -> Result<Vec<Value>, ApiError> {
        self.request(path, query)
            .await?
            .map_or_else(|| Ok(Vec::new()), read_items)
    }

    async fn request(&self, path: &str, query: &[(&str, &str)]) -> Result<Option<Value>, ApiError> {
        let url = self.api_base.join(path).map_err(|_| ApiError::Internal)?;
        let response = self
            .http
            .get(url)
            .query(query)
            .query(&[("key", self.api_key.as_str()), ("alt", "json")])
            .header(header::ACCEPT, "application/json")
            .timeout(self.data_timeout)
            .send()
            .await
            .map_err(|_| analysis_error())?;
        if !response.status().is_success() {
            // HttpError, incluida la cuota agotada, omite el canal. La URL contiene la clave.
            eprintln!(
                "YouTube Data API respondió HTTP {}",
                response.status().as_u16()
            );
            return Ok(None);
        }
        if response.status() == StatusCode::NO_CONTENT {
            return Ok(Some(Value::Object(serde_json::Map::new())));
        }
        let bytes = response.bytes().await.map_err(|_| analysis_error())?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|error| ApiError::Provider(StatusCode::BAD_REQUEST, error.to_string()))?;
        // JsonModel devuelve el texto si falla json.loads(); el cliente Python
        // espera un objeto y la excepción resultante se traduce a 500.
        serde_json::from_str(text)
            .map(Some)
            .map_err(|_| analysis_error())
    }
}

pub(crate) fn analysis_error() -> ApiError {
    ApiError::Provider(StatusCode::INTERNAL_SERVER_ERROR, ANALYSIS_ERROR.into())
}

fn read_items(mut body: Value) -> Result<Vec<Value>, ApiError> {
    match body
        .as_object_mut()
        .ok_or_else(analysis_error)?
        .remove("items")
    {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) => Ok(items),
        _ => Err(analysis_error()),
    }
}

fn required_string(value: &Value) -> Result<String, ApiError> {
    value.as_str().map(str::to_owned).ok_or_else(analysis_error)
}

fn base_url(key: &str, default: &str) -> Result<Url, ApiError> {
    let value = env::var(key).unwrap_or_else(|_| default.to_owned());
    let mut url = Url::parse(&value).map_err(|_| ApiError::Internal)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(ApiError::Internal);
    }
    if !url.path().ends_with('/') {
        url.path_segments_mut()
            .map_err(|_| ApiError::Internal)?
            .push("");
    }
    Ok(url)
}

fn timeout(key: &str, default_ms: u64) -> Result<Duration, ApiError> {
    env::var(key)
        .ok()
        .map_or(Ok(default_ms), |value| {
            value.parse::<u64>().map_err(|_| ApiError::Internal)
        })
        .and_then(|ms| {
            if ms == 0 {
                Err(ApiError::Internal)
            } else {
                Ok(Duration::from_millis(ms))
            }
        })
}

#[cfg(test)]
#[path = "youtube_client_tests.rs"]
mod tests;
