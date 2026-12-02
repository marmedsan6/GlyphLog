//! Adaptación de las peticiones y respuestas HTTP al servicio de entradas.

use std::collections::HashMap;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, OriginalUri, Path, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::Redirect,
    routing::{get, post},
};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    services::ServeDir,
};
use uuid::Uuid;

use crate::{
    auth::{JwtVerifier, bearer_token},
    collection::{EntryCreate, EntryPage, EntryUpdate, ListQuery, query_integer},
    collection_service, cover,
    entry_form::{EntryForm, MAX_BODY_SIZE},
    entry_repository::Entry,
    entry_service,
    error::ApiError,
    progress::ProgressUpdate,
    progress_history::{self, HistoryPage, ResetRequest},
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
        .route(
            "/api/v1/entries",
            get(collection_redirect).post(collection_redirect),
        )
        .route(
            "/api/v1/entries/",
            get(list_entries)
                .post(create_entry)
                .layer(DefaultBodyLimit::max(MAX_BODY_SIZE)),
        )
        .route(
            "/api/v1/entries/{entry_id}",
            get(get_entry).put(update_entry).delete(delete_entry),
        )
        .route(
            "/api/v1/entries/{entry_id}/cover",
            post(upload_cover).layer(DefaultBodyLimit::max(MAX_BODY_SIZE)),
        )
        .route("/api/v1/entries/{entry_id}/progress", post(update_progress))
        .route(
            "/api/v1/entries/{entry_id}/progress/reset",
            post(reset_progress),
        )
        .route(
            "/api/v1/entries/{entry_id}/progress/history",
            get(get_history),
        )
        .nest_service("/uploads/covers", ServeDir::new(cover::DIRECTORY))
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

async fn collection_redirect(OriginalUri(uri): OriginalUri) -> Redirect {
    let path = "/api/v1/entries/";
    Redirect::temporary(
        &uri.query()
            .map_or_else(|| path.to_owned(), |query| format!("{path}?{query}")),
    )
}

async fn list_entries(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Json<EntryPage>, ApiError> {
    let token = bearer_token(&headers)?;
    let query = query_params(uri.query()).and_then(|params| ListQuery::parse(&params));
    collection_service::list_entries(&state.pool, &state.jwt, token, query)
        .await
        .map(Json)
}

async fn create_entry(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: Request,
) -> Result<(StatusCode, Json<Entry>), ApiError> {
    let mut form = EntryForm::read(request).await?;
    let token = bearer_token(&headers)?;
    let cover = form.take_cover();
    let fields = EntryCreate::parse(form.fields).and_then(|data| Ok((data, cover?)));
    collection_service::create_entry(&state.pool, &state.jwt, token, fields)
        .await
        .map(|entry| (StatusCode::CREATED, Json(entry)))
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

async fn update_entry(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Entry>, ApiError> {
    let content = parse_json(&headers, &body)?;
    let token = bearer_token(&headers)?;
    let fields = with_entry_id(&id, EntryUpdate::parse(content));
    collection_service::update_entry(&state.pool, &state.jwt, token, fields)
        .await
        .map(Json)
}

async fn delete_entry(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let token = bearer_token(&headers)?;
    let entry_id = parse_id(&id).map_err(ApiError::Invalid);
    collection_service::delete_entry(&state.pool, &state.jwt, token, entry_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn upload_cover(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    request: Request,
) -> Result<Json<Entry>, ApiError> {
    let mut form = EntryForm::read(request).await?;
    let token = bearer_token(&headers)?;
    let content = form
        .take_cover()
        .and_then(|cover| cover.ok_or_else(|| ApiError::Invalid("Field required".into())));
    let fields = with_entry_id(&id, content);
    cover::replace(&state.pool, &state.jwt, token, fields)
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
    let fields = with_entry_id(
        &id,
        ProgressUpdate::parse(content).map_err(ApiError::Invalid),
    );
    entry_service::update_progress(&state.pool, &state.jwt, token, fields)
        .await
        .map(Json)
}

async fn reset_progress(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Entry>, ApiError> {
    let content = parse_json(&headers, &body)?;
    let token = bearer_token(&headers)?;
    let fields = with_entry_id(&id, ResetRequest::parse(content).map_err(ApiError::Invalid));
    progress_history::reset(&state.pool, &state.jwt, token, fields)
        .await
        .map(Json)
}

async fn get_history(
    State(state): State<AppState>,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Json<HistoryPage>, ApiError> {
    let token = bearer_token(&headers)?;
    let params = query_params(uri.query())?;
    let limit = query_integer(&params, "limit", 20).map_err(ApiError::Invalid);
    let fields = with_entry_id(&id, limit);
    progress_history::get_history(
        &state.pool,
        &state.jwt,
        token,
        fields,
        params.get("cursor").map(String::as_str),
    )
    .await
    .map(Json)
}

fn query_params(query: Option<&str>) -> Result<HashMap<String, String>, ApiError> {
    serde_urlencoded::from_str(query.unwrap_or_default())
        .map_err(|_| ApiError::Invalid("Consulta inválida".into()))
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

fn with_entry_id<T>(id: &str, content: Result<T, ApiError>) -> Result<(Uuid, T), ApiError> {
    match (parse_id(id), content) {
        (Ok(entry_id), Ok(update)) => Ok((entry_id, update)),
        (Err(id), Err(ApiError::Invalid(body))) => Err(ApiError::Invalid(format!("{id}; {body}"))),
        (Err(detail), _) => Err(ApiError::Invalid(detail)),
        (_, Err(error)) => Err(error),
    }
}
