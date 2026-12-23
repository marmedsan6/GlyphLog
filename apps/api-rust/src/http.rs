//! Adaptación de las peticiones y respuestas HTTP a los servicios.

use std::{
    borrow::Cow,
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
};

use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{ConnectInfo, DefaultBodyLimit, OriginalUri, Path, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Redirect, Response},
    routing::{delete, get, post},
};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use tokio::sync::OnceCell;
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    services::ServeDir,
};
use uuid::Uuid;

use crate::{
    account_input::{Activation, AssistantTokenRequest, Credentials, device_uuid, google_token},
    account_service::{AccountService, RegisterResponse, TokenResponse},
    ai_quota,
    auth::{JwtVerifier, authenticate, authenticate_jwt, bearer_token},
    avatar,
    chat_bedrock::ChatBedrock,
    collection::{EntryCreate, EntryPage, EntryUpdate, ListQuery, query_integer},
    collection_service, conversation_service, cover,
    device_service::{self, ActivationResponse, DeviceList, PairingResponse},
    discover_clients::MangaList,
    discover_service::{DiscoverService, SeasonPeriod},
    entry_form::{EntryForm, MAX_BODY_SIZE},
    entry_repository::{Entry, EntryType},
    entry_service,
    error::ApiError,
    external_search::{ExternalSearchService, GamePlaytime, SearchResponse},
    glyphai_input,
    glyphai_proposals::{self, Proposal},
    glyphai_service, home_service,
    import_input::{ParseRequest, execute_request, python_trim},
    import_service::{self, ExecuteResponse, ParseResponse},
    llm::{JsonLlm, LlmError},
    profile_service::{self, AvatarResponse, ProfileResponse},
    progress::ProgressUpdate,
    progress_history::{self, HistoryPage, ResetRequest},
    proxy_headers::{ClientHost, ForwardedScheme},
    rate_limit, recommendation_service,
    season::GameWindow,
    stats_service::{self, Overview},
    youtube_client::YoutubeClient,
    youtube_service,
};

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    jwt: JwtVerifier,
    account: Arc<AccountService>,
    llm: Arc<OnceCell<Result<JsonLlm, LlmError>>>,
    chat_llm: Arc<OnceCell<Result<ChatBedrock, LlmError>>>,
    catalog: Arc<ExternalSearchService>,
    discover: Arc<DiscoverService>,
}

pub(crate) fn router(
    pool: PgPool,
    jwt: JwtVerifier,
    allowed_origins: Vec<HeaderValue>,
    account: AccountService,
) -> Router {
    let discover = Arc::new(DiscoverService::from_env());
    router_with_discover(pool, jwt, allowed_origins, account, discover)
}

fn router_with_discover(
    pool: PgPool,
    jwt: JwtVerifier,
    allowed_origins: Vec<HeaderValue>,
    account: AccountService,
    discover: Arc<DiscoverService>,
) -> Router {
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
        .route("/api/v1/auth/register", post(register))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/google", post(google))
        .route("/api/v1/devices", get(devices_redirect))
        .route("/api/v1/devices/", get(list_devices))
        .route("/api/v1/devices/{device_id}", delete(revoke_device))
        .route(
            "/api/v1/devices/pair",
            post(pair_device).delete(revoke_reserved_device),
        )
        .route("/api/v1/devices/assistant", post(create_assistant_token))
        .route(
            "/api/v1/devices/activate",
            post(activate_device).delete(revoke_reserved_device),
        )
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
        .route(
            "/api/v1/users/me",
            get(get_profile)
                .patch(update_profile)
                .layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/api/v1/users/me/avatar",
            post(upload_avatar)
                .delete(delete_avatar)
                .layer(DefaultBodyLimit::disable()),
        )
        .route("/api/v1/stats/overview", get(stats_overview))
        .route("/api/v1/external/search", get(search_external))
        .route("/api/v1/external/games/playtime", get(game_playtime))
        .route(
            "/api/v1/recommendations/generate",
            post(generate_recommendations),
        )
        .route("/api/v1/discover/youtube/analyze", post(analyze_youtube))
        .route("/api/v1/discover/anime-season", get(discover_anime_season))
        .route("/api/v1/discover/manga", get(discover_manga))
        .route("/api/v1/discover/games", get(discover_games))
        .route("/api/v1/home/me", get(home_me))
        .route("/api/v1/home/for-you", get(home_for_you))
        .route(
            "/api/v1/ai/chat",
            post(glyphai_chat).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/v1/ai/conversations", get(glyphai_list))
        .route(
            "/api/v1/ai/conversations/{conversation_id}",
            get(glyphai_detail).delete(glyphai_delete),
        )
        .route(
            "/api/v1/ai/conversations/{conversation_id}/proposals/{proposal_id}/save",
            post(glyphai_save_proposal),
        )
        .route(
            "/api/v1/ai/conversations/{conversation_id}/proposals/{proposal_id}/discard",
            post(glyphai_discard_proposal),
        )
        .route("/api/v1/ai/recommendations", post(glyphai_recommendations))
        .route("/api/v1/ai/youtube", post(glyphai_youtube))
        .route(
            "/api/v1/import/parse",
            post(import_parse).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/api/v1/import/execute",
            post(import_execute).layer(DefaultBodyLimit::disable()),
        )
        .nest_service("/uploads/covers", ServeDir::new(cover::DIRECTORY))
        .nest(
            "/uploads/avatars",
            Router::new()
                .fallback_service(ServeDir::new(avatar::DIRECTORY))
                .layer(middleware::from_fn(avatar_static)),
        )
        .layer(cors)
        .with_state(AppState {
            pool,
            jwt,
            account: Arc::new(account),
            llm: Arc::default(),
            chat_llm: Arc::default(),
            catalog: Arc::new(ExternalSearchService::from_env()),
            discover,
        })
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
}

async fn health() -> Json<Health> {
    Json(Health { status: "ok" })
}

async fn register(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<RegisterResponse>), ApiError> {
    let credentials = Credentials::parse(parse_json(&headers, &body)?, true)?;
    state
        .account
        .limiter
        .check(rate_limit::Route::Register, client_host(peer, client))?;
    let response = state.account.register(&state.pool, credentials).await?;
    Ok((StatusCode::CREATED, Json(response)))
}

async fn login(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<TokenResponse>, ApiError> {
    let credentials = Credentials::parse(parse_json(&headers, &body)?, false)?;
    state
        .account
        .limiter
        .check(rate_limit::Route::Login, client_host(peer, client))?;
    state
        .account
        .login(&state.pool, credentials)
        .await
        .map(Json)
}

async fn google(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<RegisterResponse>, ApiError> {
    let token = google_token(parse_json(&headers, &body)?)?;
    state
        .account
        .limiter
        .check(rate_limit::Route::Google, client_host(peer, client))?;
    state.account.google(&state.pool, &token).await.map(Json)
}

fn client_host(
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
) -> ClientHost {
    client.map_or_else(
        || {
            ClientHost::from(peer.map_or(
                Ipv4Addr::LOCALHOST.into(),
                |Extension(ConnectInfo(addr))| addr.ip(),
            ))
        },
        |Extension(host)| host,
    )
}

async fn devices_redirect(
    OriginalUri(uri): OriginalUri,
    forwarded: Option<Extension<ForwardedScheme>>,
    headers: HeaderMap,
) -> Redirect {
    let path = "/api/v1/devices/";
    let path = uri
        .query()
        .map_or_else(|| path.to_owned(), |query| format!("{path}?{query}"));
    let host = headers
        .get(header::HOST)
        .and_then(|host| host.to_str().ok());
    let location = host.map_or_else(
        || path.clone(),
        |host| {
            let scheme = forwarded.map_or_else(
                || uri.scheme_str().unwrap_or("http"),
                |Extension(ForwardedScheme(scheme))| scheme,
            );
            format!("{scheme}://{host}{path}")
        },
    );
    Redirect::temporary(&location)
}

async fn pair_device(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<PairingResponse>), ApiError> {
    let response = device_service::pair(&state.pool, &state.jwt, bearer_token(&headers)?).await?;
    Ok((StatusCode::CREATED, Json(response)))
}

async fn activate_device(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ActivationResponse>, ApiError> {
    let activation = Activation::parse(parse_json(&headers, &body)?)?;
    device_service::activate(&state.pool, activation)
        .await
        .map(Json)
}

async fn create_assistant_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<ActivationResponse>), ApiError> {
    let token = bearer_token(&headers)?;
    let request = parse_json(&headers, &body).and_then(AssistantTokenRequest::parse);
    let response =
        device_service::create_assistant(&state.pool, &state.jwt, token, request).await?;
    Ok((StatusCode::CREATED, Json(response)))
}

async fn list_devices(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<DeviceList>, ApiError> {
    device_service::list(&state.pool, &state.jwt, bearer_token(&headers)?)
        .await
        .map(Json)
}

async fn revoke_device(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    revoke_device_id(&state, &headers, &id).await
}

async fn revoke_reserved_device(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    // Axum prioriza las rutas estáticas. FastAPI delega este DELETE en {device_id}.
    let id = uri.path().rsplit('/').next().unwrap_or_default();
    revoke_device_id(&state, &headers, id).await
}

async fn revoke_device_id(
    state: &AppState,
    headers: &HeaderMap,
    raw: &str,
) -> Result<StatusCode, ApiError> {
    let id = device_uuid(raw);
    device_service::revoke(&state.pool, &state.jwt, bearer_token(headers)?, id).await?;
    Ok(StatusCode::NO_CONTENT)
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
    let cover = form.take_file();
    let fields = EntryCreate::parse(form.fields).and_then(|data| Ok((data, cover?)));
    collection_service::create_entry(&state.pool, &state.jwt, token, fields, state.catalog)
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
        .take_file()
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

async fn get_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ProfileResponse>, ApiError> {
    profile_service::get(&state.pool, &state.jwt, bearer_token(&headers)?)
        .await
        .map(Json)
}

async fn update_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ProfileResponse>, ApiError> {
    // Esta ruta de FastAPI exige un Content-Type JSON antes de activar el parser.
    // Los bytes sin ese encabezado llegan a la validación del modelo tras el JWT.
    let body = if !body.is_empty()
        && headers
            .get(header::CONTENT_TYPE)
            .is_none_or(|v| v.is_empty())
    {
        Value::Bool(false)
    } else {
        parse_json(
            &headers,
            body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&body),
        )?
    };
    profile_service::update(&state.pool, &state.jwt, bearer_token(&headers)?, body)
        .await
        .map(Json)
}

async fn upload_avatar(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: Request,
) -> Result<Json<AvatarResponse>, ApiError> {
    let mut form = EntryForm::read_with_file(request, "avatar", Some(avatar::MAX_SIZE + 1)).await?;
    profile_service::upload_avatar(
        &state.pool,
        &state.jwt,
        bearer_token(&headers)?,
        form.take_file(),
    )
    .await
    .map(Json)
}

async fn delete_avatar(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ProfileResponse>, ApiError> {
    profile_service::delete_avatar(&state.pool, &state.jwt, bearer_token(&headers)?)
        .await
        .map(Json)
}

async fn stats_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Overview>, ApiError> {
    stats_service::overview(&state.pool, &state.jwt, bearer_token(&headers)?)
        .await
        .map(Json)
}

async fn import_parse(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ParseResponse>, ApiError> {
    let body = strict_json(&headers, &body)?;
    let token = bearer_token(&headers)?;
    let user_id = authenticate_jwt(&mut *state.pool.acquire().await?, &state.jwt, token).await?;
    let llm = completion_client(&state).await?;
    let request = ParseRequest::parse(body).map_err(ApiError::Invalid)?;
    ai_quota::consume(&state.pool, user_id, ai_quota::IMPORT).await?;
    import_service::parse(&state.pool, llm, user_id, request)
        .await
        .map(Json)
}

async fn import_execute(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ExecuteResponse>, ApiError> {
    let body = strict_json(&headers, &body)?;
    let token = bearer_token(&headers)?;
    let mut db = state.pool.acquire().await?;
    let user_id = authenticate_jwt(&mut db, &state.jwt, token).await?;
    // FastAPI resuelve esta dependencia en ambas rutas, aunque execute no invoque el modelo.
    completion_client(&state).await?;
    let entries = execute_request(body).map_err(ApiError::Invalid)?;
    Ok(Json(
        import_service::execute(&mut db, &state.catalog, user_id, entries).await,
    ))
}

async fn search_external(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Json<SearchResponse>, ApiError> {
    let token = bearer_token(&headers)?;
    let mut tx = state.pool.begin().await?;
    authenticate(&mut tx, &state.jwt, token).await?;
    let params = query_params(uri.query())?;
    let query = params.get("q");
    let raw_kind = params.get("type");
    let kind = raw_kind.and_then(|kind| EntryType::parse(kind));
    let mut errors = Vec::new();
    if query.is_none() {
        errors.push("Field required");
    }
    if raw_kind.is_some() && kind.is_none() {
        errors.push("Input should be 'anime', 'manga' or 'game'");
    }
    if !errors.is_empty() {
        return Err(ApiError::Invalid(errors.join("; ")));
    }
    let query = python_trim(query.map_or("", String::as_str));
    if query.chars().count() < 3 {
        return Err(ApiError::BadRequest(
            "La consulta de búsqueda debe tener al menos 3 caracteres",
        ));
    }
    let response = state.catalog.search(query, kind).await;
    // get_db cierra la sesión de FastAPI sin commit para estas lecturas.
    tx.rollback().await?;
    Ok(Json(response))
}

async fn game_playtime(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Json<GamePlaytime>, ApiError> {
    let token = bearer_token(&headers)?;
    let mut tx = state.pool.begin().await?;
    authenticate(&mut tx, &state.jwt, token).await?;
    let params = query_params(uri.query())?;
    let title = python_trim(
        params
            .get("title")
            .ok_or_else(|| ApiError::Invalid("Field required".into()))?,
    );
    if title.is_empty() {
        return Err(ApiError::BadRequest("El título del juego es obligatorio"));
    }
    let response = state.catalog.playtime(title).await;
    tx.rollback().await?;
    Ok(Json(response))
}

async fn generate_recommendations(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<recommendation_service::Response>, ApiError> {
    let body = strict_json(&headers, &body)?;
    let token = bearer_token(&headers)?;
    let user = authenticate_jwt(&mut *state.pool.acquire().await?, &state.jwt, token).await?;
    let llm = completion_client(&state).await?;
    let request = recommendation_service::Request::parse(body)?;
    ai_quota::consume(&state.pool, user, ai_quota::RECOMMENDATIONS).await?;
    recommendation_service::generate(&state.pool, llm, &state.catalog, user, request)
        .await
        .map(Json)
}

async fn analyze_youtube(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<youtube_service::Response>, ApiError> {
    let body = strict_json(&headers, &body)?;
    let token = bearer_token(&headers)?;
    let user = authenticate_jwt(&mut *state.pool.acquire().await?, &state.jwt, token).await?;
    let client = YoutubeClient::from_env()?;
    let llm = JsonLlm::bedrock_default_chain().await;
    let channels = youtube_service::channels(&body)?;
    ai_quota::consume(&state.pool, user, ai_quota::YOUTUBE).await?;
    youtube_service::analyze(&state.pool, client, &llm, user, channels)
        .await
        .map(Json)
}

// Rutas públicas de descubrimiento: no leen `Authorization` ni usan la base de datos, así
// que la respuesta es la misma para todos y puede guardarse en cachés compartidas.
async fn discover_anime_season(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
) -> Result<Response, ApiError> {
    let params = query_params(uri.query())?;
    let period = SeasonPeriod::parse(params.get("period").map(String::as_str))?;
    Ok(public_json(state.discover.anime_season(period).await?))
}

async fn discover_manga(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
) -> Result<Response, ApiError> {
    let params = query_params(uri.query())?;
    let list = MangaList::parse(params.get("list").map(String::as_str))?;
    Ok(public_json(state.discover.manga(list).await?))
}

async fn discover_games(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
) -> Result<Response, ApiError> {
    let params = query_params(uri.query())?;
    let window = GameWindow::parse(params.get("window").map(String::as_str))?;
    Ok(public_json(state.discover.games(window).await?))
}

fn public_json<T: Serialize>(body: T) -> Response {
    ([(header::CACHE_CONTROL, "public, max-age=300")], Json(body)).into_response()
}

// Capa personal de la portada: con sesión, como `/stats/overview`, y nunca guardada en cachés.
async fn home_me(State(state): State<AppState>, headers: HeaderMap) -> Result<Response, ApiError> {
    let token = bearer_token(&headers)?;
    let body = home_service::me(&state.pool, &state.jwt, token, &state.discover).await?;
    Ok(private_json(body))
}

async fn home_for_you(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let token = bearer_token(&headers)?;
    let body = home_service::for_you(&state.pool, &state.jwt, token, &state.discover).await?;
    Ok(private_json(body))
}

fn private_json<T: Serialize>(body: T) -> Response {
    ([(header::CACHE_CONTROL, "private, no-store")], Json(body)).into_response()
}

async fn glyphai_user(state: &AppState, headers: &HeaderMap) -> Result<Uuid, ApiError> {
    let token = bearer_token(headers)?;
    authenticate_jwt(&mut *state.pool.acquire().await?, &state.jwt, token).await
}

async fn glyphai_chat(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, ApiError> {
    let body = strict_json(&headers, &body)?;
    let user = glyphai_user(&state, &headers).await?;
    let request = glyphai_input::ChatRequest::parse(&body)?;
    ai_quota::consume(&state.pool, user, ai_quota::CHAT).await?;
    let body = glyphai_service::chat(state.pool, state.chat_llm, user, request).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/event-stream; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
            (
                axum::http::HeaderName::from_static("x-accel-buffering"),
                "no",
            ),
        ],
        body,
    )
        .into_response())
}

async fn glyphai_list(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Json<conversation_service::Page>, ApiError> {
    let user = glyphai_user(&state, &headers).await?;
    let (page, limit) = glyphai_input::pagination(&query_params(uri.query())?)?;
    conversation_service::list(&state.pool, user, page, limit)
        .await
        .map(Json)
}

async fn glyphai_detail(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<conversation_service::Detail>, ApiError> {
    let user = glyphai_user(&state, &headers).await?;
    conversation_service::detail(&state.pool, user, device_uuid(&id)?)
        .await
        .map(Json)
}

async fn glyphai_delete(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let user = glyphai_user(&state, &headers).await?;
    conversation_service::delete(&state.pool, user, device_uuid(&id)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn glyphai_save_proposal(
    State(state): State<AppState>,
    Path((conversation, proposal)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Json<Proposal>, ApiError> {
    decide_proposal(&state, &headers, &conversation, &proposal, true).await
}

async fn glyphai_discard_proposal(
    State(state): State<AppState>,
    Path((conversation, proposal)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Json<Proposal>, ApiError> {
    decide_proposal(&state, &headers, &conversation, &proposal, false).await
}

async fn decide_proposal(
    state: &AppState,
    headers: &HeaderMap,
    conversation: &str,
    proposal: &str,
    save: bool,
) -> Result<Json<Proposal>, ApiError> {
    // Solo la sesión web: un token de asistente (MCP) no puede confirmar por el usuario.
    let user = glyphai_user(state, headers).await?;
    let (conversation, proposal) = (device_uuid(conversation)?, device_uuid(proposal)?);
    glyphai_proposals::decide(&state.pool, user, conversation, proposal, save)
        .await
        .map(Json)
}

async fn glyphai_recommendations(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<glyphai_service::WithConversation<recommendation_service::Response>>, ApiError> {
    let body = strict_json(&headers, &body)?;
    let user = glyphai_user(&state, &headers).await?;
    let llm = completion_client(&state).await?;
    let body = recommendation_service::body_object(&body)?;
    let (kind, id) = glyphai_input::combine(
        recommendation_service::Request::chat_kind(body.get("type")),
        glyphai_input::conversation_id(body.get("conversation_id")),
    )?;
    ai_quota::consume(&state.pool, user, ai_quota::RECOMMENDATIONS).await?;
    glyphai_service::recommendations(&state.pool, llm, &state.catalog, user, id, kind)
        .await
        .map(Json)
}

async fn glyphai_youtube(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<glyphai_service::WithConversation<youtube_service::Response>>, ApiError> {
    let body = strict_json(&headers, &body)?;
    let user = glyphai_user(&state, &headers).await?;
    let client = YoutubeClient::from_env()?;
    let llm = JsonLlm::bedrock_default_chain().await;
    let fields = recommendation_service::body_object(&body)?;
    let (channels, id) = glyphai_input::combine(
        youtube_service::channels(&body),
        glyphai_input::conversation_id(fields.get("conversation_id")),
    )?;
    ai_quota::consume(&state.pool, user, ai_quota::YOUTUBE).await?;
    glyphai_service::youtube(&state.pool, client, &llm, user, id, channels)
        .await
        .map(Json)
}

async fn completion_client(state: &AppState) -> Result<&JsonLlm, ApiError> {
    state
        .llm
        .get_or_init(JsonLlm::from_env)
        .await
        .as_ref()
        .map_err(|error| {
            eprintln!("Configuración de generación JSON: {error}");
            ApiError::Internal
        })
}

async fn avatar_static(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    if response.status() == StatusCode::NOT_FOUND {
        return ApiError::Missing("Not Found").into_response();
    }
    // Starlette usa la tabla MIME del entorno; el runtime Python de GlyphLog
    // no registra .webp y lo sirve como octet-stream.
    let headers = response.headers_mut();
    if headers
        .get(header::CONTENT_TYPE)
        .is_some_and(|value| value == "image/webp")
    {
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/octet-stream"),
        );
    }
    response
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
    if headers.contains_key(header::CONTENT_TYPE) && !json_content_type(headers) {
        return Ok(Value::Bool(false));
    }
    serde_json::from_slice(body).map_err(|_| ApiError::Invalid("JSON decode error".into()))
}

fn strict_json(headers: &HeaderMap, body: &[u8]) -> Result<Value, ApiError> {
    if body.is_empty() {
        return Ok(Value::Null);
    }
    if !json_content_type(headers) {
        return Ok(Value::Bool(false));
    }
    let text = import_json_text(body)
        .ok_or(ApiError::BadRequest("There was an error parsing the body"))?;
    serde_json::from_str(&text).map_err(|_| ApiError::Invalid("JSON decode error".into()))
}

fn import_json_text(body: &[u8]) -> Option<Cow<'_, str>> {
    // json.loads(bytes) de FastAPI detecta el BOM y también UTF-16/32 sin BOM.
    let (body, width, little_endian) = match body {
        [0xff, 0xfe, 0, 0, rest @ ..] => (rest, 4, true),
        [0, 0, 0xfe, 0xff, rest @ ..] => (rest, 4, false),
        [0xff, 0xfe, rest @ ..] => (rest, 2, true),
        [0xfe, 0xff, rest @ ..] => (rest, 2, false),
        [0, 0, _, _, ..] => (body, 4, false),
        [_, 0, 0, 0, ..] => (body, 4, true),
        [0, _, ..] => (body, 2, false),
        [_, 0, ..] => (body, 2, true),
        _ => {
            let body = body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(body);
            return std::str::from_utf8(body).ok().map(Cow::Borrowed);
        }
    };
    if width == 2 {
        let (units, remaining) = body.as_chunks::<2>();
        if !remaining.is_empty() {
            return None;
        }
        let decode = if little_endian {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        };
        char::decode_utf16(units.iter().copied().map(decode))
            .collect::<Result<String, _>>()
            .ok()
            .map(Cow::Owned)
    } else {
        let (units, remaining) = body.as_chunks::<4>();
        if !remaining.is_empty() {
            return None;
        }
        let decode = if little_endian {
            u32::from_le_bytes
        } else {
            u32::from_be_bytes
        };
        units
            .iter()
            .copied()
            .map(decode)
            .map(char::from_u32)
            .collect::<Option<String>>()
            .map(Cow::Owned)
    }
}

fn json_content_type(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|content_type| {
            let mime = content_type
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            mime.strip_prefix("application/")
                .is_some_and(|subtype| subtype == "json" || subtype.ends_with("+json"))
        })
}

fn with_entry_id<T>(id: &str, content: Result<T, ApiError>) -> Result<(Uuid, T), ApiError> {
    match (parse_id(id), content) {
        (Ok(entry_id), Ok(update)) => Ok((entry_id, update)),
        (Err(id), Err(ApiError::Invalid(body))) => Err(ApiError::Invalid(format!("{id}; {body}"))),
        (Err(detail), _) => Err(ApiError::Invalid(detail)),
        (_, Err(error)) => Err(error),
    }
}

#[cfg(test)]
#[path = "discover_http_tests.rs"]
mod discover_tests;

#[cfg(test)]
#[path = "home_http_tests.rs"]
mod home_tests;
