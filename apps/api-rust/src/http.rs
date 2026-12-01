//! Adaptación de las peticiones y respuestas HTTP al servicio de entradas.

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, Method, header},
    routing::{get, post},
};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use tower_http::cors::{AllowOrigin, CorsLayer};
use uuid::Uuid;

use crate::{
    auth::{JwtVerifier, bearer_token},
    entry_repository::Entry,
    entry_service,
    error::ApiError,
    progress::ProgressUpdate,
};

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    jwt: JwtVerifier,
}

pub(crate) fn router(pool: PgPool, jwt: JwtVerifier, allowed_origins: Vec<HeaderValue>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(allowed_origins))
        .allow_credentials(true)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([
            header::ACCEPT,
            header::ACCEPT_LANGUAGE,
            header::CONTENT_LANGUAGE,
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
        ]);
    Router::new()
        .route("/health", get(health))
        .route("/api/v1/entries/{entry_id}", get(get_entry))
        .route("/api/v1/entries/{entry_id}/progress", post(update_progress))
        .layer(cors)
        .with_state(AppState { pool, jwt })
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
}

async fn health() -> Json<Health> {
    Json(Health { status: "ok" })
}

async fn get_entry(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Entry>, ApiError> {
    let token = bearer_token(&headers)?;
    let entry_id = parse_id(&id).map_err(ApiError::Invalid);
    entry_service::get_entry(&state.pool, &state.jwt, token, entry_id)
        .await
        .map(Json)
}

async fn update_progress(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Entry>, ApiError> {
    // FastAPI descarta JSON mal formado antes de resolver la autenticación. La validación
    // de campos ocurre después, junto con la ruta, y comparte el mismo formato de error.
    let content = parse_json(&headers, &body)?;
    let token = bearer_token(&headers)?;
    let fields = parse_progress(&id, content);
    entry_service::update_progress(&state.pool, &state.jwt, token, fields)
        .await
        .map(Json)
}

fn parse_id(raw: &str) -> Result<Uuid, String> {
    Uuid::parse_str(raw).map_err(|error| format!("Input should be a valid UUID, {error}"))
}

fn parse_json(headers: &HeaderMap, body: &[u8]) -> Result<Value, ApiError> {
    if body.is_empty() {
        return Ok(Value::Null);
    }
    let is_json = headers.get(header::CONTENT_TYPE).is_none_or(|value| {
        value.to_str().ok().is_some_and(|content_type| {
            let mime = content_type
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            mime.strip_prefix("application/")
                .is_some_and(|subtype| subtype == "json" || subtype.ends_with("+json"))
        })
    });
    if !is_json {
        return Ok(Value::Bool(false));
    }
    serde_json::from_slice(body).map_err(|_| ApiError::Invalid("JSON decode error".into()))
}

fn parse_progress(id: &str, content: Value) -> Result<(Uuid, ProgressUpdate), ApiError> {
    match (parse_id(id), ProgressUpdate::parse(content)) {
        (Ok(entry_id), Ok(update)) => Ok((entry_id, update)),
        (Err(id), Err(body)) => Err(ApiError::Invalid(format!("{id}; {body}"))),
        (Err(detail), _) | (_, Err(detail)) => Err(ApiError::Invalid(detail)),
    }
}
