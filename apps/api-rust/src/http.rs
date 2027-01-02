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
    routing::get,
};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use tokio::sync::{OnceCell, Semaphore};
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    services::ServeDir,
};
use utoipa::openapi::security::{Http, HttpAuthScheme, SecurityScheme};
use utoipa_axum::{
    router::{OpenApiRouter, UtoipaMethodRouterExt},
    routes,
};
use uuid::Uuid;

use crate::simkl_service::{
    Simkl, SimklAuthorizeResponse, SimklCallback, SimklImport, SimklImportResult, SimklPreview,
    SimklSettings, SimklStatus,
};
use crate::{
    account_data_service, account_export,
    account_input::{
        AccountDeletion, Activation, AssistantTokenRequest, Credentials, PasswordChange,
        device_uuid, google_token,
    },
    account_service::{AccountService, RegisterResponse, TokenResponse},
    ai_quota,
    auth::{JwtVerifier, authenticate, authenticate_jwt, bearer_token},
    auth_repository::Account,
    avatar,
    chat_bedrock::ChatBedrock,
    collection::{EntryCreate, EntryPage, EntryUpdate, ListQuery, query_integer},
    collection_service, collection_turn, conversation_service, cover,
    details_service::{self, CatalogLink, EntryDetails},
    device_service::{self, ActivationResponse, DeviceList, PairingResponse},
    discover_clients::MangaList,
    discover_service::{DiscoverService, SeasonPeriod},
    entry_form::{EntryForm, MAX_BODY_SIZE},
    entry_repository::{Entry, EntryType},
    entry_service,
    error::{ApiError, EntryConflict, ErrorBody},
    external_search::{ExternalSearchService, GamePlaytime, SearchResponse},
    feedback_service::{self, Inbox},
    glyphai_input,
    glyphai_proposals::{self, Proposal},
    glyphai_service, home_service, import_file,
    import_input::{ParseRequest, execute_request, python_trim},
    import_service::{self, ExecuteResponse, ParseResponse},
    list_repository::{ListContents, ListFilters},
    list_service::{
        self, EntryLists, ListCollection, ListCreate, ListGenres, ListPage, ListRef, ListSummary,
        ListUpdate,
    },
    listing_service::{self, ListingPage, ListingQuery},
    llm::{JsonLlm, LlmError},
    openapi, password_service,
    profile_service::{self, AvatarResponse, ProfileResponse},
    progress::ProgressUpdate,
    progress_history::{self, HistoryPage, ResetRequest},
    proxy_headers::{ClientHost, ForwardedScheme},
    rate_limit, recommendation_service,
    season::GameWindow,
    session_service::{self, Opened, SessionList, SessionService},
    stats_service::{self, Overview},
    youtube_client::YoutubeClient,
    youtube_service,
};

#[path = "admission.rs"]
mod admission;
use admission::Admitted;

#[derive(Clone)]
struct AppState {
    /// Memoria de los cuerpos grandes que se están atendiendo.
    body_budget: Arc<Semaphore>,
    simkl: Option<Arc<Simkl>>,
    simkl_limit: Arc<rate_limit::RateLimiter>,
    /// Por usuario: cada búsqueda gasta las cuotas de catálogo que comparten todos.
    catalog_limit: Arc<rate_limit::RateLimiter>,
    import_limit: Arc<rate_limit::RateLimiter>,
    import_file_limit: Arc<rate_limit::RateLimiter>,
    /// Por usuario y tipo: decodificar y guardar imágenes cuesta memoria y disco.
    upload_limit: Arc<rate_limit::RateLimiter>,
    community_limit: Arc<rate_limit::RateLimiter>,
    /// El foro se limita por operación: publicar, responder, editar y votar no se estorban.
    forum_post_limit: Arc<rate_limit::RateLimiter>,
    forum_reply_limit: Arc<rate_limit::RateLimiter>,
    forum_edit_limit: Arc<rate_limit::RateLimiter>,
    forum_vote_limit: Arc<rate_limit::RateLimiter>,
    pool: PgPool,
    jwt: JwtVerifier,
    account: Arc<AccountService>,
    sessions: Arc<SessionService>,
    origins: Arc<Vec<HeaderValue>>,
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
    sessions: SessionService,
) -> Router {
    let discover = Arc::new(DiscoverService::from_env());
    router_with_discover(pool, jwt, allowed_origins, account, sessions, discover)
}

fn router_with_discover(
    pool: PgPool,
    jwt: JwtVerifier,
    allowed_origins: Vec<HeaderValue>,
    account: AccountService,
    sessions: SessionService,
    discover: Arc<DiscoverService>,
) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::list(allowed_origins.clone()))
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
    let (router, _) = api_routes().split_for_parts();
    let catalog = Arc::new(ExternalSearchService::from_env());
    router
        // Las rutas que necesitan más lo piden una a una, con su propio tope.
        .layer(DefaultBodyLimit::max(MAX_SMALL_BODY))
        .layer(middleware::from_fn(admission::drain_unread))
        .nest_service("/uploads/covers", ServeDir::new(cover::DIRECTORY))
        .nest(
            "/uploads/avatars",
            Router::new()
                .fallback_service(ServeDir::new(avatar::DIRECTORY))
                .layer(middleware::from_fn(avatar_static)),
        )
        .layer(cors)
        .with_state(AppState {
            body_budget: Arc::new(Semaphore::new(admission::BUDGET_KIB)),
            simkl: Simkl::from_env(catalog.clone()).map(Arc::new),
            simkl_limit: Arc::new(rate_limit::RateLimiter::new("20/minute", "20/minute")),
            catalog_limit: Arc::new(rate_limit::RateLimiter::new("30/minute", "30/minute")),
            // Cada fichero puede gastar todo el límite de AniList, que es de la aplicación.
            import_file_limit: Arc::new(rate_limit::RateLimiter::new("5/minute", "5/minute")),
            // La web envía la lista en tandas de 500: con diez cabe una colección entera.
            import_limit: Arc::new(rate_limit::RateLimiter::new("10/minute", "10/minute")),
            upload_limit: Arc::new(rate_limit::RateLimiter::new("20/minute", "20/minute")),
            community_limit: Arc::new(rate_limit::RateLimiter::new("20/hour", "20/hour")),
            forum_post_limit: Arc::new(rate_limit::RateLimiter::new("5/hour", "5/hour")),
            forum_reply_limit: Arc::new(rate_limit::RateLimiter::new("20/hour", "20/hour")),
            forum_edit_limit: Arc::new(rate_limit::RateLimiter::new("20/hour", "20/hour")),
            forum_vote_limit: Arc::new(rate_limit::RateLimiter::new("120/hour", "120/hour")),
            pool,
            jwt,
            account: Arc::new(account),
            sessions: Arc::new(sessions),
            origins: Arc::new(allowed_origins),
            llm: Arc::default(),
            chat_llm: Arc::default(),
            catalog,
            discover,
        })
}

/// Topes de los cuerpos. Los que pasan de `MAX_SMALL_BODY` entran además con `Admitted`.
const MAX_SMALL_BODY: usize = 128 * 1024;
/// Las rutas sin sesión no pasan por `Admitted`: su tope es lo único que acota la memoria de
/// miles de peticiones a la vez. Un correo, una contraseña o un token caben de sobra.
const MAX_ANONYMOUS_BODY: usize = 16 * 1024;
const MAX_PROFILE_BODY: usize = 64 * 1024;
const MAX_CHAT_BODY: usize = 2 * 1024 * 1024;
/// Tres millones de caracteres: una exportación de MyAnimeList con más de 3.000 obras.
const MAX_PARSE_BODY: usize = 4 * 1024 * 1024;
/// 500 entradas con título y notas al máximo de caracteres rondan los 3 MB.
const MAX_IMPORT_BODY: usize = 4 * 1024 * 1024;
/// Un JSON de objetos diminutos ocupa en memoria cien veces su tamaño: lo que hay que
/// limitar es cuántos valores trae. Una importación de 500 entradas ronda los 20.000.
const MAX_JSON_VALUES: usize = 100_000;

// Las redirecciones y los alias de DELETE solo reproducen el enrutado de FastAPI.
// Los servicios de ficheros, CORS y el estado se añaden después de separar el contrato.
fn api_routes() -> OpenApiRouter<AppState> {
    use utoipa::OpenApi;

    #[derive(OpenApi)]
    #[openapi(components(schemas(
        ListingQuery,
        openapi::ScreenType,
        crate::collection::SortField,
        crate::collection::SortOrder
    )))]
    struct Api;

    OpenApiRouter::with_openapi(Api::openapi())
        .routes(routes!(health))
        .routes(routes!(simkl_status, simkl_configure, simkl_disconnect))
        .routes(routes!(simkl_authorize))
        .routes(routes!(simkl_callback))
        .routes(routes!(simkl_preview))
        .routes(routes!(simkl_import))
        .routes(routes!(register).layer(DefaultBodyLimit::max(MAX_ANONYMOUS_BODY)))
        .routes(routes!(login).layer(DefaultBodyLimit::max(MAX_ANONYMOUS_BODY)))
        .routes(routes!(google).layer(DefaultBodyLimit::max(MAX_ANONYMOUS_BODY)))
        .routes(routes!(link_google).layer(DefaultBodyLimit::max(MAX_ANONYMOUS_BODY)))
        .routes(routes!(refresh_token))
        .routes(routes!(logout))
        .routes(routes!(list_sessions))
        .routes(routes!(revoke_session))
        .routes(routes!(request_recovery).layer(DefaultBodyLimit::max(MAX_ANONYMOUS_BODY)))
        .routes(routes!(recover_link).layer(DefaultBodyLimit::max(MAX_ANONYMOUS_BODY)))
        .routes(routes!(request_confirmation).layer(DefaultBodyLimit::max(MAX_ANONYMOUS_BODY)))
        .routes(routes!(confirm_email).layer(DefaultBodyLimit::max(MAX_ANONYMOUS_BODY)))
        .routes(routes!(unlink_google).layer(DefaultBodyLimit::max(MAX_ANONYMOUS_BODY)))
        .route("/api/v1/devices", get(devices_redirect))
        .routes(routes!(list_devices))
        .routes(routes!(revoke_device))
        .routes(routes!(pair_device).map(|r| r.delete(revoke_reserved_device)))
        .routes(routes!(create_assistant_token))
        .routes(routes!(unpair_device))
        .routes(
            routes!(activate_device)
                .map(|r| r.delete(revoke_reserved_device))
                .layer(DefaultBodyLimit::max(MAX_ANONYMOUS_BODY)),
        )
        .route(
            "/api/v1/entries",
            get(collection_redirect).post(collection_redirect),
        )
        .routes(routes!(list_entries, create_entry).layer(DefaultBodyLimit::max(MAX_BODY_SIZE)))
        .routes(routes!(get_entry, update_entry, delete_entry))
        .routes(routes!(entry_details))
        .routes(routes!(link_entry))
        .routes(routes!(upload_cover).layer(DefaultBodyLimit::max(MAX_BODY_SIZE)))
        .routes(routes!(update_progress))
        .routes(routes!(reset_progress))
        .routes(routes!(get_history))
        .routes(routes!(list_lists, create_list))
        .routes(routes!(preview_list))
        .routes(routes!(list_genres))
        .routes(routes!(get_list, update_list, delete_list))
        .routes(routes!(add_to_list, remove_from_list))
        .routes(routes!(entry_lists))
        .routes(routes!(comments))
        .routes(routes!(write_comment, delete_comment))
        .routes(routes!(report_comment))
        .routes(routes!(friends))
        // Axum prioriza el POST estático, pero «requests» también puede ser un username.
        .routes(routes!(request_friend).map(|r| {
            r.put(|state, headers| accept_friend(state, headers, Path("requests".into())))
                .delete(|state, headers| remove_friend(state, headers, Path("requests".into())))
        }))
        .routes(routes!(accept_friend, remove_friend))
        .routes(routes!(block_user, unblock_user))
        .routes(routes!(public_profile))
        .routes(routes!(resolve_report))
        .routes(routes!(unsuspend_user))
        .routes(routes!(forum_overview))
        .routes(routes!(forum_posts, write_forum_post))
        .routes(routes!(get_forum_post, edit_forum_post, delete_forum_post))
        .routes(routes!(vote_forum_post, unvote_forum_post))
        .routes(routes!(report_forum_post))
        .routes(routes!(forum_replies, write_forum_reply))
        .routes(routes!(edit_forum_reply, delete_forum_reply))
        .routes(routes!(report_forum_reply))
        .routes(routes!(resolve_forum_report))
        .routes(routes!(get_profile, update_profile).layer(DefaultBodyLimit::max(MAX_PROFILE_BODY)))
        .routes(routes!(delete_account))
        .routes(routes!(export_account))
        .routes(routes!(change_password))
        .routes(routes!(upload_avatar, delete_avatar).layer(DefaultBodyLimit::max(MAX_BODY_SIZE)))
        .routes(routes!(send_feedback).layer(DefaultBodyLimit::max(MAX_BODY_SIZE)))
        .routes(routes!(inbox))
        .routes(routes!(inbox_screenshot))
        .routes(routes!(inbox_done))
        .routes(routes!(stats_overview))
        .routes(routes!(search_external))
        .routes(routes!(game_playtime))
        .routes(routes!(catalog_image))
        .routes(routes!(generate_recommendations))
        .routes(routes!(analyze_youtube))
        .routes(routes!(discover_anime_season))
        .routes(routes!(discover_manga))
        .routes(routes!(discover_games))
        .routes(routes!(discover_releases))
        .routes(routes!(home_me))
        .routes(routes!(home_for_you))
        .routes(routes!(listings))
        .routes(routes!(glyphai_chat).layer(DefaultBodyLimit::max(MAX_CHAT_BODY)))
        .routes(routes!(glyphai_list))
        .routes(routes!(glyphai_detail, glyphai_delete))
        .routes(routes!(glyphai_save_proposal))
        .routes(routes!(glyphai_discard_proposal))
        .routes(routes!(glyphai_recommendations))
        .routes(routes!(glyphai_youtube))
        .routes(routes!(import_parse).layer(DefaultBodyLimit::max(MAX_PARSE_BODY)))
        .routes(routes!(import_execute).layer(DefaultBodyLimit::max(MAX_IMPORT_BODY)))
}

/// Genera la misma descripción que usa el registro de rutas, sin construir AppState.
pub fn openapi_json() -> Result<String, serde_json::Error> {
    let (_, mut api) = api_routes().split_for_parts();
    api.info = utoipa::openapi::Info::new("GlyphLog", env!("CARGO_PKG_VERSION"));
    api.components.get_or_insert_default().add_security_scheme(
        "bearer",
        SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
    );
    Ok(format!("{}\n", api.to_pretty_json()?))
}

#[derive(utoipa::ToSchema, Serialize)]
struct Health {
    #[schema(pattern = "^ok$")]
    status: &'static str,
}

#[utoipa::path(
    get, path = "/health", tag = "health",
    responses(
        (status = 200, description = "OK", body = Health),
    )
)]
async fn health() -> Json<Health> {
    Json(Health { status: "ok" })
}

#[utoipa::path(
    post, path = "/api/v1/auth/register", tag = "auth",
    request_body = openapi::UserCreate,
    responses(
        (status = 400, description = "Captcha no válido", body = ErrorBody),
        (status = 503, description = "Cloudflare no disponible", body = ErrorBody),
        (status = 201, description = "Creado", body = RegisterResponse),
        (status = 409, description = "Conflicto con el estado actual", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn register(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, HeaderMap, Json<RegisterResponse>), ApiError> {
    let input = parse_json(&headers, &body)?;

    let credentials = Credentials::parse(input, true)?;
    state
        .account
        .limiter
        .check(rate_limit::Route::Register, client_host(peer, client))?;
    let user = state.account.register(&state.pool, credentials).await?;
    let (cookies, session) = open_session(&state, &user, &headers).await?;
    // Un correo mal escrito conviene descubrirlo pronto: es la única forma de recuperar la
    // cuenta. Si no se puede mandar, la cuenta ya está creada y se pide desde el perfil.
    if let Some(mail) = state.account.mailer.clone()
        && mail.issue(&state.pool, user.id, "confirm").await.is_err()
    {
        eprintln!("No se pudo preparar el correo de confirmación de una cuenta nueva");
    }
    let response = state.account.register_response(user, session)?;
    Ok((StatusCode::CREATED, cookies, Json(response)))
}

#[utoipa::path(
    post, path = "/api/v1/auth/login", tag = "auth",
    request_body = Credentials,
    responses(
        (status = 400, description = "Se requiere captcha", body = AccountError),
        (status = 503, description = "Cloudflare no disponible", body = ErrorBody),
        (status = 200, description = "OK", body = TokenResponse),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn login(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(HeaderMap, Json<TokenResponse>), ApiError> {
    let credentials = Credentials::parse(parse_json(&headers, &body)?, false)?;
    state
        .account
        .limiter
        .check(rate_limit::Route::Login, client_host(peer, client))?;
    let user = state.account.login(&state.pool, credentials).await?;
    let (cookies, session) = open_session(&state, &user, &headers).await?;
    let response = state.account.issue_token(user.id, session)?;
    Ok((cookies, Json(response)))
}

#[utoipa::path(
    post, path = "/api/v1/auth/google", tag = "auth",
    request_body = openapi::GoogleLoginRequest,
    responses(
        (status = 200, description = "OK", body = RegisterResponse),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 409, description = "Conflicto con el estado actual", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = ErrorBody),
    )
)]
async fn google(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(HeaderMap, Json<RegisterResponse>), ApiError> {
    let token = google_token(parse_json(&headers, &body)?)?;
    state
        .account
        .limiter
        .check(rate_limit::Route::Google, client_host(peer, client))?;
    let user = state.account.google(&state.pool, &token).await?;
    let (cookies, session) = open_session(&state, &user, &headers).await?;
    let response = state.account.register_response(user, session)?;
    Ok((cookies, Json(response)))
}

#[utoipa::path(
    post, path = "/api/v1/users/me/google", tag = "users",
    security(("bearer" = [])),
    request_body = openapi::GoogleLoginRequest,
    responses(
        (status = 204, description = "Google vinculado"),
        (status = 400, description = "Identidad no válida", body = ErrorBody),
        (status = 401, description = "Se requiere una sesión web", body = ErrorBody),
        (status = 409, description = "Cuenta incompatible o ya vinculada", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Google no disponible", body = ErrorBody),
    )
)]
async fn link_google(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    let bearer = bearer_token(&headers)?;
    let token = parse_json(&headers, &body).and_then(google_token);
    state
        .account
        .limiter
        .check(rate_limit::Route::Google, client_host(peer, client))?;
    state
        .account
        .link_google(&state.pool, &state.jwt, bearer, token)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── Sesión web con cookie de refresco (etapa 4, RF-5) ───────────────────────
//
// La cookie solo viaja a `/api/v1/auth`, así que el resto de la API no la ve.
// Es `HttpOnly` (el JavaScript no puede leerla), `SameSite=Lax` y `Secure` salvo
// en desarrollo sobre http.

const REFRESH_COOKIE: &str = "glyphlog_refresh";

/// Las respuestas de sesión llevan un token en el cuerpo: no se cachean.
const NO_STORE: &str = "no-store";
/// Datos de una persona: ni la caché del navegador.
const PRIVATE: &str = "private, no-store";
const REFRESH_PATH: &str = "/api/v1/auth";

#[utoipa::path(
    post, path = "/api/v1/auth/refresh", tag = "auth",
    responses(
        (status = 200, description = "Token de acceso nuevo y cookie renovada", body = TokenResponse),
        (status = 401, description = "La sesión caducó, se cerró o se reutilizó un token", body = ErrorBody),
        (status = 403, description = "Origen no permitido", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn refresh_token(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<(HeaderMap, Json<TokenResponse>), ApiError> {
    trust_origin(&state, &headers)?;
    let presented = presented_refresh_token(&headers)
        .ok_or(ApiError::Unauthorized("No hay sesión que renovar"))?;
    let Opened {
        token,
        user_id,
        session_id,
    } = state
        .sessions
        .rotate(&state.pool, &presented, user_agent(&headers))
        .await?;
    let access = state.account.issue_token(user_id, session_id)?;
    let mut cookies = HeaderMap::new();
    cookies.append(header::CACHE_CONTROL, HeaderValue::from_static(NO_STORE));
    cookies.append(header::SET_COOKIE, refresh_cookie(&state, &token)?);
    Ok((cookies, Json(access)))
}

#[utoipa::path(
    post, path = "/api/v1/auth/logout", tag = "auth",
    responses(
        (status = 204, description = "Sesión cerrada"),
        (status = 403, description = "Origen no permitido", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<(HeaderMap, StatusCode), ApiError> {
    trust_origin(&state, &headers)?;
    if let Some(presented) = presented_refresh_token(&headers) {
        state.sessions.end(&state.pool, &presented).await?;
    }
    let mut cookies = HeaderMap::new();
    cookies.append(header::CACHE_CONTROL, HeaderValue::from_static(NO_STORE));
    cookies.append(header::SET_COOKIE, cleared_cookie(&state)?);
    Ok((cookies, StatusCode::NO_CONTENT))
}

async fn open_session(
    state: &AppState,
    user: &Account,
    headers: &HeaderMap,
) -> Result<(HeaderMap, Uuid), ApiError> {
    let Opened {
        token, session_id, ..
    } = state
        .sessions
        .start(
            &state.pool,
            user.id,
            user.hashed_password.as_deref(),
            user_agent(headers),
        )
        .await?;
    let mut cookies = HeaderMap::new();
    // La respuesta lleva un token en el cuerpo y una cookie de sesión: que no
    // la guarde ninguna caché por el camino.
    cookies.append(header::CACHE_CONTROL, HeaderValue::from_static(NO_STORE));
    cookies.append(header::SET_COOKIE, refresh_cookie(state, &token)?);
    Ok((cookies, session_id))
}

#[utoipa::path(
    get, path = "/api/v1/auth/sessions", tag = "auth",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Sesiones web abiertas, la más reciente primero", body = SessionList),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn list_sessions(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SessionList>, ApiError> {
    session_service::list(&state.pool, &state.jwt, bearer_token(&headers)?)
        .await
        .map(Json)
}

#[utoipa::path(
    delete, path = "/api/v1/auth/sessions/{session_id}", tag = "auth",
    security(("bearer" = [])),
    params(
        ("session_id" = Uuid, Path)
    ),
    responses(
        (status = 204, description = "Sesión cerrada"),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "No es una sesión tuya o ya estaba cerrada", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn revoke_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let token = bearer_token(&headers)?;
    session_service::revoke(&state.pool, &state.jwt, token, device_uuid(&id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(utoipa::ToSchema, Serialize)]
struct AccountError {
    code: String,
    detail: String,
}

#[derive(utoipa::ToSchema, serde::Deserialize)]
struct MailRequest {
    #[schema(format=Email)]
    email: String,
    captcha_token: Option<String>,
}

#[derive(utoipa::ToSchema, Serialize)]
struct LinkPassword {
    token: String,
    #[schema(min_length = 8, max_length = 128)]
    new_password: String,
}

#[derive(utoipa::ToSchema, Serialize)]
struct MailToken {
    token: String,
}

fn mailer(state: &AppState) -> Result<Arc<crate::Mailer>, ApiError> {
    state
        .account
        .mailer
        .clone()
        .ok_or(crate::mail_service::DISABLED)
}

#[utoipa::path(
    post, path = "/api/v1/auth/recover/request", tag = "auth",
    request_body = MailRequest,
    responses(
        (status = 202, description = "Solicitud aceptada"),
        (status = 400, description = "Enlace o captcha no válido", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Demasiadas peticiones", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = ErrorBody),
    )
)]
async fn request_recovery(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    state
        .account
        .limiter
        .check(rate_limit::Route::Mail, client_host(peer, client))?;
    let mail = mailer(&state)?;
    let input: MailRequest = serde_json::from_value(parse_json(&headers, &body)?)
        .map_err(|_| ApiError::Invalid("Se requiere el correo".into()))?;
    let email = crate::account_input::normalize_email(&input.email)
        .ok_or(ApiError::Invalid("Correo no válido".into()))?;
    state
        .account
        .turnstile
        .check(input.captcha_token.as_deref(), "recover")
        .await?;
    mail.request(state.pool.clone(), email);
    Ok(StatusCode::ACCEPTED)
}

#[utoipa::path(
    post, path = "/api/v1/auth/recover/link", tag = "auth",
    request_body = LinkPassword,
    responses(
        (status = 204, description = "Contraseña cambiada; se cierran todas las sesiones y los dispositivos"),
        (status = 400, description = "Enlace o captcha no válido", body = AccountError),
        (status = 413, description = "Cuerpo demasiado grande", body = String),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Demasiadas peticiones", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = ErrorBody),
    )
)]
async fn recover_link(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    state
        .account
        .limiter
        .check(rate_limit::Route::Redeem, client_host(peer, client))?;
    mailer(&state)?;
    let input = parse_json(&headers, &body)?;
    let token = input
        .get("token")
        .and_then(Value::as_str)
        .ok_or(ApiError::LinkInvalid)?;
    let password = crate::account_input::new_password(crate::account_input::body_object(&input)?)?;
    let email = crate::mail_service::recover(&state.pool, token, password).await?;
    state.account.forgive(&email)?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/users/me/email/confirmation", tag = "users",
    security(("bearer" = [])),
    responses(
        (status = 202, description = "Solicitud aceptada"),
        (status = 401, description = "Se requiere sesión web", body = ErrorBody),
        (status = 409, description = "Estado de cuenta incompatible", body = ErrorBody),
        (status = 429, description = "Demasiadas peticiones", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = ErrorBody),
    )
)]
async fn request_confirmation(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    state
        .account
        .limiter
        .check(rate_limit::Route::Mail, client_host(peer, client))?;
    let session = crate::auth::authenticate_session(
        &mut *state.pool.acquire().await?,
        &state.jwt,
        bearer_token(&headers)?,
    )
    .await?;
    if session.session_id.is_none() {
        return Err(ApiError::Unauthorized("Inicia sesión de nuevo"));
    }
    mailer(&state)?
        .issue(&state.pool, session.user_id, "confirm")
        .await?;
    Ok(StatusCode::ACCEPTED)
}

#[utoipa::path(
    post, path = "/api/v1/auth/email/confirm", tag = "auth",
    request_body = MailToken,
    responses(
        (status = 204, description = "Operación completada"),
        (status = 400, description = "Enlace o captcha no válido", body = AccountError),
        (status = 413, description = "Cuerpo demasiado grande", body = String),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Demasiadas peticiones", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = ErrorBody),
    )
)]
async fn confirm_email(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, ApiError> {
    state
        .account
        .limiter
        .check(rate_limit::Route::Redeem, client_host(peer, client))?;
    mailer(&state)?;
    let input = parse_json(&headers, &body)?;
    let token = input
        .get("token")
        .and_then(Value::as_str)
        .ok_or(ApiError::LinkInvalid)?;
    crate::mail_service::confirm(&state.pool, token).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete, path = "/api/v1/users/me/google", tag = "users",
    security(("bearer" = [])),
    responses(
        (status = 204, description = "Operación completada"),
        (status = 401, description = "Se requiere sesión web", body = ErrorBody),
        (status = 409, description = "Estado de cuenta incompatible", body = ErrorBody),
        (status = 429, description = "Demasiadas peticiones", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn unlink_google(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    state
        .account
        .limiter
        .check(rate_limit::Route::Google, client_host(peer, client))?;
    crate::account_service::unlink_google(&state.pool, &state.jwt, bearer_token(&headers)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── Contraseña (SPEC-recuperacion-cuenta.md) ─────────────────────────────────

#[utoipa::path(
    put, path = "/api/v1/users/me/password", tag = "users",
    security(("bearer" = [])),
    request_body = PasswordChange,
    responses(
        (status = 204, description = "Contraseña cambiada; se cierran las demás sesiones y los dispositivos"),
        (status = 400, description = "La contraseña actual no es correcta", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 409, description = "La cuenta entra con Google", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn change_password(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<impl IntoResponse, ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    let token = bearer_token(&headers)?;
    let request = parse_json(&headers, &body).and_then(PasswordChange::parse);
    state
        .account
        .limiter
        .check(rate_limit::Route::Password, client_host(peer, client))?;
    password_service::change_password(&state.pool, &state.jwt, token, request).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── Descargar los datos y borrar la cuenta (RF-7 y RF-9) ─────────────────────

#[utoipa::path(
    get, path = "/api/v1/users/me/export", tag = "users",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Todos los datos de la cuenta", body = Object),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = ErrorBody),
    )
)]
async fn export_account(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    // La sesión va antes del turno: sin ella no se hace cola.
    web_user(&state, &headers).await?;
    let turn = collection_turn::export().await?;
    let token = bearer_token(&headers)?;
    let body = account_export::start(&state.pool, &state.jwt, token, turn).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"glyphlog-datos.json\"",
            ),
            (header::CACHE_CONTROL, NO_STORE),
        ],
        body,
    )
        .into_response())
}

#[utoipa::path(
    delete, path = "/api/v1/users/me", tag = "users",
    security(("bearer" = [])),
    request_body = AccountDeletion,
    responses(
        (status = 204, description = "Cuenta y datos eliminados"),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 422, description = "Falta la confirmación", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn delete_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<(HeaderMap, StatusCode), ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    let token = bearer_token(&headers)?;
    let confirmed = parse_json(&headers, &body).and_then(|body| AccountDeletion::check(&body));
    account_data_service::delete(
        &state.pool,
        &state.jwt,
        token,
        confirmed,
        state.simkl.clone(),
        &state.catalog,
    )
    .await?;
    let mut cookies = HeaderMap::new();
    cookies.append(header::SET_COOKIE, cleared_cookie(&state)?);
    Ok((cookies, StatusCode::NO_CONTENT))
}

// ── Mensajes de «¿Echas algo en falta?» y su buzón (hito 1.2.1) ──────────────

#[utoipa::path(
    post, path = "/api/v1/feedback", tag = "feedback",
    security(("bearer" = [])),
    request_body(content = openapi::FeedbackForm, content_type = "multipart/form-data"),
    responses(
        (status = 204, description = "Mensaje recibido"),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de mensajes alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn send_feedback(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: Admitted<Request>,
) -> Result<StatusCode, ApiError> {
    let Admitted {
        body: request,
        permit: _permit,
    } = request;
    let token = bearer_token(&headers)?;
    let form = EntryForm::read_with_file(request, "screenshot", None).await?;
    feedback_service::send(
        &state.pool,
        &state.jwt,
        &state.upload_limit,
        token,
        form,
        user_agent(&headers),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get, path = "/api/v1/inbox", tag = "feedback",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Mensajes sin atender, el último primero", body = Inbox),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 403, description = "La cuenta no administra GlyphLog", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn inbox(State(state): State<AppState>, headers: HeaderMap) -> Result<Response, ApiError> {
    let token = bearer_token(&headers)?;
    let inbox =
        feedback_service::inbox(&state.pool, &state.jwt, state.account.admin, token).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(inbox)).into_response())
}

#[utoipa::path(
    get, path = "/api/v1/inbox/{message_id}/screenshot", tag = "feedback",
    security(("bearer" = [])),
    params(("message_id" = Uuid, Path)),
    responses(
        (status = 200, description = "OK", content_type = "image/webp", body = [u8]),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 403, description = "La cuenta no administra GlyphLog", body = ErrorBody),
        (status = 404, description = "No existe o no tiene captura", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn inbox_screenshot(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let token = bearer_token(&headers)?;
    let id = parse_id(&id).map_err(ApiError::Invalid);
    let image =
        feedback_service::screenshot(&state.pool, &state.jwt, state.account.admin, token, id)
            .await?;
    let headers = [
        (header::CONTENT_TYPE, "image/webp"),
        (header::CACHE_CONTROL, PRIVATE),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    Ok((headers, image))
}

#[utoipa::path(
    post, path = "/api/v1/inbox/{message_id}/done", tag = "feedback",
    security(("bearer" = [])),
    params(("message_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Atendido: deja de salir en el buzón"),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 403, description = "La cuenta no administra GlyphLog", body = ErrorBody),
        (status = 404, description = "Ese mensaje no existe", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn inbox_done(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let token = bearer_token(&headers)?;
    let id = parse_id(&id).map_err(ApiError::Invalid);
    feedback_service::mark_done(&state.pool, &state.jwt, state.account.admin, token, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn refresh_cookie(state: &AppState, token: &str) -> Result<HeaderValue, ApiError> {
    cookie_header(state, token, state.sessions.max_age())
}

fn cleared_cookie(state: &AppState) -> Result<HeaderValue, ApiError> {
    cookie_header(state, "", 0)
}

fn cookie_header(state: &AppState, token: &str, max_age: i64) -> Result<HeaderValue, ApiError> {
    let secure = if state.sessions.cookie_secure() {
        "; Secure"
    } else {
        ""
    };
    let value = format!(
        "{REFRESH_COOKIE}={token}; Path={REFRESH_PATH}; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}"
    );
    HeaderValue::from_str(&value).map_err(|_| ApiError::Internal)
}

/// Un token de refresco siempre mide lo mismo: `rt_` y 32 bytes en hexadecimal.
/// Cualquier cosa más larga no puede ser nuestra, así que se descarta antes de
/// hashearla en vez de gastar memoria y CPU en ella.
const MAX_REFRESH_TOKEN_LEN: usize = 128;

fn presented_refresh_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            (name == REFRESH_COOKIE && value.len() <= MAX_REFRESH_TOKEN_LEN)
                .then(|| value.to_owned())
        })
}

fn user_agent(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
}

/// Los endpoints que van con cookie se niegan a responder a un origen ajeno.
///
/// `SameSite=Lax` ya frena casi todo, pero esto es la segunda cerradura: si el
/// navegador manda `Origin` (lo hace siempre en un POST) y no está en la lista,
/// la petición no pasa. Las herramientas de línea de comandos no mandan `Origin`
/// y siguen funcionando con su Bearer.
fn trust_origin(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return Ok(());
    };
    if state.origins.iter().any(|allowed| allowed == origin) {
        Ok(())
    } else {
        Err(ApiError::Forbidden("Origen no permitido"))
    }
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

#[utoipa::path(
    post, path = "/api/v1/devices/pair", tag = "devices",
    security(("bearer" = [])),
    responses(
        (status = 201, description = "Creado", body = PairingResponse),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 409, description = "Conflicto con el estado actual", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn pair_device(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<PairingResponse>), ApiError> {
    let response = device_service::pair(&state.pool, &state.jwt, bearer_token(&headers)?).await?;
    Ok((StatusCode::CREATED, Json(response)))
}

#[utoipa::path(
    post, path = "/api/v1/devices/activate", tag = "devices",
    request_body = Activation,
    responses(
        (status = 200, description = "OK", body = ActivationResponse),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 410, description = "Código caducado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn activate_device(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ActivationResponse>, ApiError> {
    let activation = Activation::parse(parse_json(&headers, &body)?)?;
    // El código es corto para poder escribirlo a mano: sin límite se podría adivinar.
    state
        .account
        .limiter
        .check(rate_limit::Route::Activate, client_host(peer, client))?;
    device_service::activate(&state.pool, activation)
        .await
        .map(Json)
}

/// Lo llama el propio dispositivo al desvincularse, con su token: no conoce su id ni tiene la
/// sesión web. Un 401 significa que ese token ya no valía.
#[utoipa::path(
    post, path = "/api/v1/devices/unpair", tag = "devices",
    security(("bearer" = [])),
    responses(
        (status = 204, description = "Dispositivo revocado"),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn unpair_device(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    device_service::unpair(&state.pool, bearer_token(&headers)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/devices/assistant", tag = "devices",
    security(("bearer" = [])),
    request_body = AssistantTokenRequest,
    responses(
        (status = 201, description = "Creado", body = ActivationResponse),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 409, description = "Conflicto con el estado actual", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn create_assistant_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<(StatusCode, Json<ActivationResponse>), ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    let token = bearer_token(&headers)?;
    let request = parse_json(&headers, &body).and_then(AssistantTokenRequest::parse);
    let response =
        device_service::create_assistant(&state.pool, &state.jwt, token, request).await?;
    Ok((StatusCode::CREATED, Json(response)))
}

#[utoipa::path(
    get, path = "/api/v1/devices/", tag = "devices",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "OK", body = DeviceList),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn list_devices(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<DeviceList>, ApiError> {
    device_service::list(&state.pool, &state.jwt, bearer_token(&headers)?)
        .await
        .map(Json)
}

#[utoipa::path(
    delete, path = "/api/v1/devices/{device_id}", tag = "devices",
    security(("bearer" = [])),
    params(
        ("device_id" = Uuid, Path)
    ),
    responses(
        (status = 204, description = "Sin contenido"),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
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

#[utoipa::path(
    get, path = "/api/v1/entries/", tag = "entries",
    security(("bearer" = [])),
    params(ListQuery),
    responses(
        (status = 200, description = "OK", body = EntryPage),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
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

#[utoipa::path(
    post, path = "/api/v1/entries/", tag = "entries",
    security(("bearer" = [])),
    request_body(content(
        (openapi::EntryMultipart = "multipart/form-data"),
        (openapi::EntryFields = "application/x-www-form-urlencoded")
    )),
    responses(
        (status = 201, description = "Creado", body = Entry),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 409, description = "Conflicto con el estado actual", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn create_entry(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: Admitted<Request>,
) -> Result<(StatusCode, Json<Entry>), ApiError> {
    let Admitted {
        body: request,
        permit: _permit,
    } = request;
    let mut form = EntryForm::read(request).await?;
    let token = bearer_token(&headers)?;
    let cover = form.take_file();
    let fields = EntryCreate::parse(form.fields).and_then(|data| Ok((data, cover?)));
    collection_service::create_entry(
        &state.pool,
        &state.jwt,
        &state.upload_limit,
        &state.catalog_limit,
        token,
        fields,
        state.catalog,
    )
    .await
    .map(|entry| (StatusCode::CREATED, Json(entry)))
}

#[utoipa::path(
    get, path = "/api/v1/entries/{entry_id}", tag = "entries",
    security(("bearer" = [])),
    params(
        ("entry_id" = Uuid, Path)
    ),
    responses(
        (status = 200, description = "OK", body = Entry),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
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

#[utoipa::path(
    put, path = "/api/v1/entries/{entry_id}", tag = "entries",
    security(("bearer" = [])),
    params(
        ("entry_id" = Uuid, Path)
    ),
    request_body = EntryUpdate,
    responses(
        (status = 200, description = "OK", body = Entry),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 409, description = "Edición desactualizada (code = entry_modified), historial incompatible o título duplicado", body = EntryConflict),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn update_entry(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<Entry>, ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    let content = parse_json(&headers, &body)?;
    let token = bearer_token(&headers)?;
    let fields = with_entry_id(&id, EntryUpdate::parse(content));
    collection_service::update_entry(&state.pool, &state.jwt, token, fields, &state.catalog)
        .await
        .map(Json)
}

#[utoipa::path(
    delete, path = "/api/v1/entries/{entry_id}", tag = "entries",
    security(("bearer" = [])),
    params(
        ("entry_id" = Uuid, Path)
    ),
    responses(
        (status = 204, description = "Sin contenido"),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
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

#[utoipa::path(
    get, path = "/api/v1/entries/{entry_id}/details", tag = "entries",
    security(("bearer" = [])),
    params(
        ("entry_id" = Uuid, Path)
    ),
    responses(
        (status = 200, description = "Bloques de catálogo disponibles. Los que no aporta ninguna fuente van vacíos", body = EntryDetails),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn entry_details(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<EntryDetails>, ApiError> {
    let token = bearer_token(&headers)?;
    let entry_id = parse_id(&id).map_err(ApiError::Invalid);
    details_service::entry_details(&state.pool, &state.jwt, token, &state.catalog, entry_id)
        .await
        .map(Json)
}

#[utoipa::path(
    put, path = "/api/v1/entries/{entry_id}/catalog-link", tag = "entries",
    security(("bearer" = [])),
    params(
        ("entry_id" = Uuid, Path)
    ),
    request_body = CatalogLink,
    responses(
        (status = 200, description = "Entrada vinculada. Solo se completan los datos que estaban vacíos", body = Entry),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "La entrada no existe o el catálogo no tiene esa obra", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 503, description = "El catálogo no responde", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn link_entry(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<Entry>, ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    let token = bearer_token(&headers)?;
    let request = with_entry_id(
        &id,
        parse_json(&headers, &body).and_then(CatalogLink::parse),
    );
    details_service::link(&state.pool, &state.jwt, token, &state.catalog, request)
        .await
        .map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/entries/{entry_id}/cover", tag = "entries",
    security(("bearer" = [])),
    params(
        ("entry_id" = Uuid, Path)
    ),
    request_body(content = openapi::CoverUpload, content_type = "multipart/form-data"),
    responses(
        (status = 200, description = "OK", body = Entry),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn upload_cover(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    request: Admitted<Request>,
) -> Result<Json<Entry>, ApiError> {
    let Admitted {
        body: request,
        permit: _permit,
    } = request;
    let mut form = EntryForm::read(request).await?;
    let token = bearer_token(&headers)?;
    let content = form
        .take_file()
        .and_then(|cover| cover.ok_or_else(|| ApiError::Invalid("Field required".into())));
    let fields = with_entry_id(&id, content);
    cover::replace(&state.pool, &state.jwt, &state.upload_limit, token, fields)
        .await
        .map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/entries/{entry_id}/progress", tag = "entries",
    security(("bearer" = [])),
    params(
        ("entry_id" = Uuid, Path)
    ),
    request_body = ProgressUpdate,
    responses(
        (status = 200, description = "OK", body = Entry),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn update_progress(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<Entry>, ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    // `Admitted` ya ha comprobado la sesión. La validación de campos ocurre después, junto
    // con la ruta, y comparte el mismo formato de error que el JSON mal formado.
    let content = parse_json(&headers, &body)?;
    let token = bearer_token(&headers)?;
    let fields = with_entry_id(
        &id,
        ProgressUpdate::parse(content).map_err(ApiError::Invalid),
    );
    entry_service::update_progress(&state.pool, &state.jwt, token, fields, &state.catalog)
        .await
        .map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/entries/{entry_id}/progress/reset", tag = "entries",
    security(("bearer" = [])),
    params(
        ("entry_id" = Uuid, Path)
    ),
    request_body = ResetRequest,
    responses(
        (status = 200, description = "OK", body = Entry),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn reset_progress(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<Entry>, ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    let content = parse_json(&headers, &body)?;
    let token = bearer_token(&headers)?;
    let fields = with_entry_id(&id, ResetRequest::parse(content).map_err(ApiError::Invalid));
    progress_history::reset(&state.pool, &state.jwt, token, fields)
        .await
        .map(Json)
}

#[utoipa::path(
    get, path = "/api/v1/entries/{entry_id}/progress/history", tag = "entries",
    security(("bearer" = [])),
    params(("entry_id" = Uuid, Path), openapi::HistoryQuery),
    responses(
        (status = 200, description = "OK", body = HistoryPage),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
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

// ── Comunidad y moderación ──────────────────────────────────────────────────
use crate::{
    comment_service,
    community::{
        Comment, CommentPage, CommentReport, CommentWrite, FriendRequest, FriendRequestResult,
        FriendsOverview, PublicProfile, ReportResolution,
    },
    friend_service, moderation_service,
};

fn community_input<T: serde::de::DeserializeOwned>(
    headers: &HeaderMap,
    body: &[u8],
) -> Result<T, ApiError> {
    serde_json::from_value(parse_json(headers, body)?)
        .map_err(|_| ApiError::Invalid("Revisa los datos enviados.".into()))
}

#[utoipa::path(
    get, path = "/api/v1/entries/{entry_id}/comments", tag = "comments",
    security(("bearer" = [])),
    params(("entry_id" = Uuid, Path), ("page" = Option<i64>, Query, nullable=false, minimum=1, description="Por defecto, 1"), ("limit" = Option<i64>, Query, nullable=false, minimum=1, maximum=100, description="Por defecto, 20")),
    responses(
        (status = 200, description = "OK", body = CommentPage),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn comments(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;
    let params = query_params(uri.query())?;
    let page = query_integer(&params, "page", 1).map_err(ApiError::Invalid)?;
    let limit = query_integer(&params, "limit", 20).map_err(ApiError::Invalid)?;

    let result = comment_service::page(&state.pool, user, id, page, limit).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(result)).into_response())
}

#[utoipa::path(
    put, path = "/api/v1/entries/{entry_id}/comment", tag = "comments",
    security(("bearer" = [])),
    params(("entry_id" = Uuid, Path)),
    request_body = CommentWrite,
    responses(
        (status = 200, description = "OK", body = Comment),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de 20 por hora", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn write_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Admitted<Bytes>,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    state
        .community_limit
        .check_user(rate_limit::Route::Comment, user)?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    let input: CommentWrite = community_input(&headers, &body.body)?;
    let result = comment_service::write(&state.pool, user, id, input).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(result)).into_response())
}

#[utoipa::path(
    delete, path = "/api/v1/entries/{entry_id}/comment", tag = "comments",
    security(("bearer" = [])),
    params(("entry_id" = Uuid, Path)),
    responses(
        (status = 204, description = "OK"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn delete_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    comment_service::delete(&state.pool, user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/comments/{comment_id}/report", tag = "comments",
    security(("bearer" = [])),
    params(("comment_id" = Uuid, Path)),
    request_body = CommentReport,
    responses(
        (status = 204, description = "OK"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de 20 por hora", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn report_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Admitted<Bytes>,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    state
        .community_limit
        .check_user(rate_limit::Route::Report, user)?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    let input: CommentReport = community_input(&headers, &body.body)?;
    comment_service::report(&state.pool, user, id, input.reason).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get, path = "/api/v1/friends", tag = "friends",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "OK", body = FriendsOverview),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn friends(State(state): State<AppState>, headers: HeaderMap) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    let result = friend_service::overview(&state.pool, user).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(result)).into_response())
}

#[utoipa::path(
    post, path = "/api/v1/friends/requests", tag = "friends",
    security(("bearer" = [])),
    request_body = FriendRequest,
    responses(
        (status = 200, description = "OK", body = FriendRequestResult),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 409, description = "La relación ya existe", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de 20 por hora", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn request_friend(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    state
        .community_limit
        .check_user(rate_limit::Route::FriendRequest, user)?;

    let input: FriendRequest = community_input(&headers, &body.body)?;
    let result = friend_service::request(&state.pool, user, &input.username).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(result)).into_response())
}

#[utoipa::path(
    put, path = "/api/v1/friends/{username}", tag = "friends",
    security(("bearer" = [])),
    params(("username" = String, Path)),
    responses(
        (status = 204, description = "OK"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn accept_friend(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(username): Path<String>,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    friend_service::change(&state.pool, user, &username, friend_service::Change::Accept).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete, path = "/api/v1/friends/{username}", tag = "friends",
    security(("bearer" = [])),
    params(("username" = String, Path)),
    responses(
        (status = 204, description = "OK"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn remove_friend(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(username): Path<String>,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    friend_service::change(&state.pool, user, &username, friend_service::Change::Remove).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put, path = "/api/v1/blocks/{username}", tag = "blocks",
    security(("bearer" = [])),
    params(("username" = String, Path)),
    responses(
        (status = 204, description = "OK"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn block_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(username): Path<String>,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    friend_service::change(&state.pool, user, &username, friend_service::Change::Block).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete, path = "/api/v1/blocks/{username}", tag = "blocks",
    security(("bearer" = [])),
    params(("username" = String, Path)),
    responses(
        (status = 204, description = "OK"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn unblock_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(username): Path<String>,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    friend_service::change(
        &state.pool,
        user,
        &username,
        friend_service::Change::Unblock,
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get, path = "/api/v1/users/{username}", tag = "users",
    security(("bearer" = [])),
    params(("username" = String, Path)),
    responses(
        (status = 200, description = "OK", body = PublicProfile),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn public_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(username): Path<String>,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    let result = friend_service::profile(&state.pool, user, &username).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(result)).into_response())
}

#[utoipa::path(
    post, path = "/api/v1/inbox/reports/{report_id}/resolve", tag = "feedback",
    security(("bearer" = [])),
    params(("report_id" = Uuid, Path)),
    request_body = ReportResolution,
    responses(
        (status = 204, description = "OK"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn resolve_report(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Admitted<Bytes>,
) -> Result<StatusCode, ApiError> {
    let user = state
        .account
        .admin
        .authenticate(
            &mut *state.pool.acquire().await?,
            &state.jwt,
            bearer_token(&headers)?,
        )
        .await?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    let input: ReportResolution = community_input(&headers, &body.body)?;
    moderation_service::resolve(&state.pool, user, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete, path = "/api/v1/inbox/suspended/{user_id}", tag = "feedback",
    security(("bearer" = [])),
    params(("user_id" = Uuid, Path)),
    responses(
        (status = 204, description = "OK"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn unsuspend_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    state
        .account
        .admin
        .authenticate(
            &mut *state.pool.acquire().await?,
            &state.jwt,
            bearer_token(&headers)?,
        )
        .await?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    moderation_service::unsuspend(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── Foro (hito 1.2.5) ───────────────────────────────────────────────────────
//
// Todo pide sesión web: un token de dispositivo no vale. Leer basta con tener cuenta; publicar,
// responder, votar y editar piden además correo confirmado, nombre y no estar suspendido.

use crate::{
    forum::{
        ForumOverview, ForumPage, ForumPost, ForumPostWrite, ForumQuery, ForumReply,
        ForumReplyPage, ForumReplyWrite, ForumReportResolution,
    },
    forum_service,
};

#[utoipa::path(
    get, path = "/api/v1/forum/overview", tag = "forum",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "OK", body = ForumOverview),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn forum_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    let result = forum_service::overview(&state.pool, user).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(result)).into_response())
}

#[utoipa::path(
    get, path = "/api/v1/forum/posts", tag = "forum",
    security(("bearer" = [])),
    params(
        ("section" = Option<String>, Query, nullable = false, description = "questions, recommendations, anime_manga, games, series_movies o glyphlog"),
        ("mine" = Option<bool>, Query, nullable = false, description = "Solo las propias. Por defecto, false"),
        ("sort" = Option<String>, Query, nullable = false, description = "popular (por defecto) o recent"),
        ("page" = Option<i64>, Query, nullable = false, minimum = 1, description = "Por defecto, 1"),
        ("limit" = Option<i64>, Query, nullable = false, minimum = 1, maximum = 50, description = "Por defecto, 20"),
    ),
    responses(
        (status = 200, description = "OK", body = ForumPage),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn forum_posts(
    State(state): State<AppState>,
    headers: HeaderMap,
    OriginalUri(uri): OriginalUri,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    let query = ForumQuery::parse(&query_params(uri.query())?)?;

    let result = forum_service::page(&state.pool, user, query).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(result)).into_response())
}

#[utoipa::path(
    post, path = "/api/v1/forum/posts", tag = "forum",
    security(("bearer" = [])),
    request_body = ForumPostWrite,
    responses(
        (status = 201, description = "Publicada", body = ForumPost),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de 5 publicaciones por hora", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn write_forum_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    state
        .forum_post_limit
        .check_user(rate_limit::Route::ForumPost, user)?;

    let input: ForumPostWrite = community_input(&headers, &body.body)?;
    let result = forum_service::publish(&state.pool, user, input).await?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, PRIVATE)],
        Json(result),
    )
        .into_response())
}

#[utoipa::path(
    get, path = "/api/v1/forum/posts/{post_id}", tag = "forum",
    security(("bearer" = [])),
    params(("post_id" = Uuid, Path)),
    responses(
        (status = 200, description = "OK", body = ForumPost),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn get_forum_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    let result = forum_service::post(&state.pool, user, id).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(result)).into_response())
}

#[utoipa::path(
    put, path = "/api/v1/forum/posts/{post_id}", tag = "forum",
    security(("bearer" = [])),
    params(("post_id" = Uuid, Path)),
    request_body = ForumPostWrite,
    responses(
        (status = 200, description = "OK", body = ForumPost),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de 20 ediciones por hora", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn edit_forum_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Admitted<Bytes>,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    state
        .forum_edit_limit
        .check_user(rate_limit::Route::ForumEdit, user)?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    let input: ForumPostWrite = community_input(&headers, &body.body)?;
    let result = forum_service::edit(&state.pool, user, id, input).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(result)).into_response())
}

#[utoipa::path(
    delete, path = "/api/v1/forum/posts/{post_id}", tag = "forum",
    security(("bearer" = [])),
    params(("post_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Borrada, con sus respuestas y sus votos"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn delete_forum_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    forum_service::delete(&state.pool, user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put, path = "/api/v1/forum/posts/{post_id}/vote", tag = "forum",
    security(("bearer" = [])),
    params(("post_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Votada, o ya lo estaba"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de 120 votos por hora", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn vote_forum_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    set_forum_vote(&state, &headers, id, true).await
}

#[utoipa::path(
    delete, path = "/api/v1/forum/posts/{post_id}/vote", tag = "forum",
    security(("bearer" = [])),
    params(("post_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Sin voto, o no lo tenía"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de 120 votos por hora", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn unvote_forum_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    set_forum_vote(&state, &headers, id, false).await
}

async fn set_forum_vote(
    state: &AppState,
    headers: &HeaderMap,
    id: String,
    add: bool,
) -> Result<StatusCode, ApiError> {
    let user = web_user(state, headers).await?;
    state
        .forum_vote_limit
        .check_user(rate_limit::Route::ForumVote, user)?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    forum_service::vote(&state.pool, user, id, add).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/forum/posts/{post_id}/report", tag = "forum",
    security(("bearer" = [])),
    params(("post_id" = Uuid, Path)),
    request_body = CommentReport,
    responses(
        (status = 204, description = "OK"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de 20 denuncias por hora", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn report_forum_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Admitted<Bytes>,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    state
        .community_limit
        .check_user(rate_limit::Route::Report, user)?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    let input: CommentReport = community_input(&headers, &body.body)?;
    forum_service::report_post(&state.pool, user, id, input.reason).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get, path = "/api/v1/forum/posts/{post_id}/replies", tag = "forum",
    security(("bearer" = [])),
    params(
        ("post_id" = Uuid, Path),
        ("page" = Option<i64>, Query, nullable = false, minimum = 1, description = "Por defecto, 1"),
        ("limit" = Option<i64>, Query, nullable = false, minimum = 1, maximum = 100, description = "Por defecto, 50"),
    ),
    responses(
        (status = 200, description = "OK", body = ForumReplyPage),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn forum_replies(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;
    let params = query_params(uri.query())?;
    let page = query_integer(&params, "page", 1).map_err(ApiError::Invalid)?;
    let limit = query_integer(&params, "limit", 50).map_err(ApiError::Invalid)?;

    let result = forum_service::replies(&state.pool, user, id, page, limit).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(result)).into_response())
}

#[utoipa::path(
    post, path = "/api/v1/forum/posts/{post_id}/replies", tag = "forum",
    security(("bearer" = [])),
    params(("post_id" = Uuid, Path)),
    request_body = ForumReplyWrite,
    responses(
        (status = 201, description = "Respondida", body = ForumReply),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de 20 respuestas por hora", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn write_forum_reply(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Admitted<Bytes>,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    state
        .forum_reply_limit
        .check_user(rate_limit::Route::ForumReply, user)?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    let input: ForumReplyWrite = community_input(&headers, &body.body)?;
    let result = forum_service::reply(&state.pool, user, id, input).await?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, PRIVATE)],
        Json(result),
    )
        .into_response())
}

#[utoipa::path(
    put, path = "/api/v1/forum/replies/{reply_id}", tag = "forum",
    security(("bearer" = [])),
    params(("reply_id" = Uuid, Path)),
    request_body = ForumReplyWrite,
    responses(
        (status = 200, description = "OK", body = ForumReply),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de 20 ediciones por hora", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn edit_forum_reply(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Admitted<Bytes>,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    state
        .forum_edit_limit
        .check_user(rate_limit::Route::ForumEdit, user)?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    let input: ForumReplyWrite = community_input(&headers, &body.body)?;
    let result = forum_service::edit_reply(&state.pool, user, id, input).await?;
    Ok(([(header::CACHE_CONTROL, PRIVATE)], Json(result)).into_response())
}

#[utoipa::path(
    delete, path = "/api/v1/forum/replies/{reply_id}", tag = "forum",
    security(("bearer" = [])),
    params(("reply_id" = Uuid, Path)),
    responses(
        (status = 204, description = "Borrada"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn delete_forum_reply(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    forum_service::delete_reply(&state.pool, user, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/forum/replies/{reply_id}/report", tag = "forum",
    security(("bearer" = [])),
    params(("reply_id" = Uuid, Path)),
    request_body = CommentReport,
    responses(
        (status = 204, description = "OK"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de 20 denuncias por hora", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn report_forum_reply(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Admitted<Bytes>,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    state
        .community_limit
        .check_user(rate_limit::Route::Report, user)?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    let input: CommentReport = community_input(&headers, &body.body)?;
    forum_service::report_reply(&state.pool, user, id, input.reason).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/inbox/forum-reports/{report_id}/resolve", tag = "forum",
    security(("bearer" = [])),
    params(("report_id" = Uuid, Path)),
    request_body = ForumReportResolution,
    responses(
        (status = 204, description = "OK"),
        (status = 401, description = "Se necesita una sesión web", body = ErrorBody),
        (status = 403, description = "Sin permiso", body = ErrorBody),
        (status = 404, description = "No encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn resolve_forum_report(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Admitted<Bytes>,
) -> Result<StatusCode, ApiError> {
    let user = state
        .account
        .admin
        .authenticate(
            &mut *state.pool.acquire().await?,
            &state.jwt,
            bearer_token(&headers)?,
        )
        .await?;
    let id = parse_id(&id).map_err(ApiError::Invalid)?;

    let input: ForumReportResolution = community_input(&headers, &body.body)?;
    moderation_service::resolve_forum(&state.pool, user, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ── Favoritas y «Mis listas» (ADR-045) ───────────────────────────────────────
//
// `{list_id}` es `favorites` o el id de una lista propia: el corazón de una portada es meter y
// sacar esa entrada de `favorites`.

#[utoipa::path(
    get, path = "/api/v1/lists", tag = "lists",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Favoritas y las listas propias, con sus primeras portadas", body = ListCollection),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn list_lists(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ListCollection>, ApiError> {
    list_service::all(&state.pool, &state.jwt, bearer_token(&headers)?)
        .await
        .map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/lists", tag = "lists",
    security(("bearer" = [])),
    request_body = ListCreate,
    responses(
        (status = 201, description = "Creada", body = ListSummary),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos o demasiadas listas", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn create_list(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<(StatusCode, Json<ListSummary>), ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    let token = bearer_token(&headers)?;
    let request = parse_json(&headers, &body).and_then(ListCreate::parse);
    let list = list_service::create(&state.pool, &state.jwt, token, request).await?;
    Ok((StatusCode::CREATED, Json(list)))
}

#[utoipa::path(
    get, path = "/api/v1/lists/preview", tag = "lists",
    security(("bearer" = [])),
    params(
        ("type" = Option<EntryType>, Query, nullable = false),
        ("status" = Option<crate::entry_repository::EntryStatus>, Query, nullable = false),
        ("genre" = Option<String>, Query, nullable = false, max_length = 100),
        ("min_rating" = Option<i16>, Query, nullable = false, minimum = 1, maximum = 10),
    ),
    responses(
        (status = 200, description = "Lo que entraría ahora en una lista con esos filtros", body = ListContents),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn preview_list(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Json<ListContents>, ApiError> {
    let token = bearer_token(&headers)?;
    let filters = serde_urlencoded::from_str::<ListFilters>(uri.query().unwrap_or_default())
        .map_err(|_| ApiError::Invalid("Los filtros no son válidos".into()))
        .and_then(list_service::check_filters);
    list_service::preview(&state.pool, &state.jwt, token, filters)
        .await
        .map(Json)
}

#[utoipa::path(
    get, path = "/api/v1/lists/genres", tag = "lists",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Géneros que hay en la colección", body = ListGenres),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn list_genres(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ListGenres>, ApiError> {
    list_service::genres(&state.pool, &state.jwt, bearer_token(&headers)?)
        .await
        .map(Json)
}

#[utoipa::path(
    get, path = "/api/v1/lists/{list_id}", tag = "lists",
    security(("bearer" = [])),
    params(
        ("list_id" = String, Path, description = "`favorites` o el id de la lista"),
        ("page" = Option<i64>, Query, nullable = false, minimum = 1, description = "Por defecto, 1"),
        ("limit" = Option<i64>, Query, nullable = false, minimum = 1, maximum = 100, description = "Por defecto, 15"),
    ),
    responses(
        (status = 200, description = "La lista y una página de sus obras", body = ListPage),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "No es una lista tuya", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn get_list(
    State(state): State<AppState>,
    Path(id): Path<String>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Json<ListPage>, ApiError> {
    let token = bearer_token(&headers)?;
    let request = ListRef::parse(&id).and_then(|list| {
        let params = query_params(uri.query())?;
        let page = query_integer(&params, "page", 1).map_err(ApiError::Invalid)?;
        let limit = query_integer(&params, "limit", 15).map_err(ApiError::Invalid)?;
        Ok((list, page, limit))
    });
    list_service::page(&state.pool, &state.jwt, token, request)
        .await
        .map(Json)
}

#[utoipa::path(
    put, path = "/api/v1/lists/{list_id}", tag = "lists",
    security(("bearer" = [])),
    params(
        ("list_id" = String, Path, description = "Id de la lista")
    ),
    request_body = ListUpdate,
    responses(
        (status = 200, description = "Guardada", body = ListSummary),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "No es una lista tuya", body = ErrorBody),
        (status = 409, description = "Favoritas no se puede editar", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn update_list(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<ListSummary>, ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    let token = bearer_token(&headers)?;
    let request = parse_json(&headers, &body).and_then(ListUpdate::parse);
    list_service::update(&state.pool, &state.jwt, token, ListRef::parse(&id), request)
        .await
        .map(Json)
}

#[utoipa::path(
    delete, path = "/api/v1/lists/{list_id}", tag = "lists",
    security(("bearer" = [])),
    params(
        ("list_id" = String, Path, description = "Id de la lista")
    ),
    responses(
        (status = 204, description = "Lista borrada; las obras siguen en la colección"),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "No es una lista tuya", body = ErrorBody),
        (status = 409, description = "Favoritas no se puede borrar", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn delete_list(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let token = bearer_token(&headers)?;
    list_service::delete(&state.pool, &state.jwt, token, ListRef::parse(&id)).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    put, path = "/api/v1/lists/{list_id}/entries/{entry_id}", tag = "lists",
    security(("bearer" = [])),
    params(
        ("list_id" = String, Path, description = "`favorites` o el id de la lista"),
        ("entry_id" = Uuid, Path)
    ),
    responses(
        (status = 204, description = "La entrada está en la lista"),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "La lista o la entrada no son tuyas", body = ErrorBody),
        (status = 409, description = "La lista se llena sola", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn add_to_list(
    State(state): State<AppState>,
    Path(ids): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    set_list_member(&state, &headers, ids, true).await
}

#[utoipa::path(
    delete, path = "/api/v1/lists/{list_id}/entries/{entry_id}", tag = "lists",
    security(("bearer" = [])),
    params(
        ("list_id" = String, Path, description = "`favorites` o el id de la lista"),
        ("entry_id" = Uuid, Path)
    ),
    responses(
        (status = 204, description = "La entrada no está en la lista y sigue en la colección"),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "La lista o la entrada no son tuyas", body = ErrorBody),
        (status = 409, description = "La lista se llena sola", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn remove_from_list(
    State(state): State<AppState>,
    Path(ids): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    set_list_member(&state, &headers, ids, false).await
}

async fn set_list_member(
    state: &AppState,
    headers: &HeaderMap,
    (list, entry): (String, String),
    included: bool,
) -> Result<StatusCode, ApiError> {
    let token = bearer_token(headers)?;
    let request = ListRef::parse(&list)
        .and_then(|list| Ok((list, parse_id(&entry).map_err(ApiError::Invalid)?)));
    list_service::set_member(&state.pool, &state.jwt, token, request, included).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get, path = "/api/v1/entries/{entry_id}/lists", tag = "lists",
    security(("bearer" = [])),
    params(
        ("entry_id" = Uuid, Path)
    ),
    responses(
        (status = 200, description = "Las listas que llena la persona, y si la entrada está en cada una", body = EntryLists),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn entry_lists(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<EntryLists>, ApiError> {
    let token = bearer_token(&headers)?;
    let entry = parse_id(&id).map_err(ApiError::Invalid);
    list_service::of_entry(&state.pool, &state.jwt, token, entry)
        .await
        .map(Json)
}

#[utoipa::path(
    get, path = "/api/v1/users/me", tag = "users",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "OK", body = ProfileResponse),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn get_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ProfileResponse>, ApiError> {
    profile_service::get(&state.pool, &state.jwt, bearer_token(&headers)?)
        .await
        .map(|profile| Json(profile.seen_by(state.account.admin)))
}

#[utoipa::path(
    patch, path = "/api/v1/users/me", tag = "users",
    security(("bearer" = [])),
    request_body = profile_service::Changes,
    responses(
        (status = 200, description = "OK", body = ProfileResponse),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 409, description = "Conflicto con el estado actual", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn update_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<ProfileResponse>, ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    // La sesión va antes que el JSON: sin ella no se gasta memoria en interpretar el cuerpo.
    web_user(&state, &headers).await?;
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
    // Se convierte antes de la siguiente espera: el JSON no se queda en memoria.
    let changes = profile_service::Changes::parse(&body);
    drop(body);
    profile_service::update(&state.pool, &state.jwt, bearer_token(&headers)?, changes)
        .await
        .map(|profile| Json(profile.seen_by(state.account.admin)))
}

#[utoipa::path(
    post, path = "/api/v1/users/me/avatar", tag = "users",
    security(("bearer" = [])),
    request_body(content = openapi::AvatarUpload, content_type = "multipart/form-data"),
    responses(
        (status = 200, description = "OK", body = AvatarResponse),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn upload_avatar(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: Admitted<Request>,
) -> Result<Json<AvatarResponse>, ApiError> {
    let Admitted {
        body: request,
        permit: _permit,
    } = request;
    let mut form = EntryForm::read_with_file(request, "avatar", Some(avatar::MAX_SIZE + 1)).await?;
    profile_service::upload_avatar(
        &state.pool,
        &state.jwt,
        &state.upload_limit,
        bearer_token(&headers)?,
        form.take_file(),
    )
    .await
    .map(Json)
}

#[utoipa::path(
    delete, path = "/api/v1/users/me/avatar", tag = "users",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "OK", body = ProfileResponse),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn delete_avatar(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ProfileResponse>, ApiError> {
    profile_service::delete_avatar(&state.pool, &state.jwt, bearer_token(&headers)?)
        .await
        .map(|profile| Json(profile.seen_by(state.account.admin)))
}

#[utoipa::path(
    get, path = "/api/v1/stats/overview", tag = "stats",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "OK", body = Overview),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn stats_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Overview>, ApiError> {
    stats_service::overview(&state.pool, &state.jwt, bearer_token(&headers)?)
        .await
        .map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/import/parse", tag = "import",
    security(("bearer" = [])),
    request_body = ParseRequest,
    responses(
        (status = 200, description = "OK", body = ParseResponse),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = openapi::AiUnavailable),
    )
)]
async fn import_parse(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<ParseResponse>, ApiError> {
    let Admitted { body, permit } = body;
    // Mientras el JSON está interpretado no se espera a nada, y se convierte enseguida: la
    // API usa un solo hilo, así que solo hay un JSON interpretado a la vez.
    let user_id = web_user(&state, &headers).await?;
    let request = ParseRequest::parse(strict_json(&headers, &body)?).map_err(ApiError::Invalid)?;
    drop((body, permit));
    if let Some(file) = import_file::read(&request.content)? {
        drop(request);
        state
            .import_file_limit
            .check_user(rate_limit::Route::ImportExecute, user_id)?;
        return import_service::parse_file(&state.pool, &state.catalog, user_id, file)
            .await
            .map(Json);
    }
    ai_quota::check_budget(&state.pool, user_id).await?;
    let llm = completion_client(&state).await?;
    import_service::parse(&state.pool, llm, user_id, request)
        .await
        .map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/import/execute", tag = "import",
    security(("bearer" = [])),
    request_body = openapi::ImportExecuteRequest,
    responses(
        (status = 200, description = "OK", body = ExecuteResponse),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn import_execute(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<ExecuteResponse>, ApiError> {
    let Admitted { body, permit } = body;
    let user_id = web_user(&state, &headers).await?;
    state
        .import_limit
        .check_user(rate_limit::Route::ImportExecute, user_id)?;
    // FastAPI resuelve esta dependencia en ambas rutas, aunque execute no invoque el modelo.
    completion_client(&state).await?;
    let entries = execute_request(strict_json(&headers, &body)?).map_err(ApiError::Invalid)?;
    drop((body, permit));
    let (response, _) =
        import_service::execute(&state.pool, state.catalog.clone(), user_id, entries).await;
    Ok(Json(response))
}

#[utoipa::path(
    get, path = "/api/v1/external/search", tag = "external",
    security(("bearer" = [])),
    params(
        ("q" = String, Query, min_length = 3),
        ("type" = Option<EntryType>, Query, nullable = false)
    ),
    responses(
        (status = 200, description = "OK", body = SearchResponse),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn search_external(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Json<SearchResponse>, ApiError> {
    let token = bearer_token(&headers)?;
    let user = authenticate_read(&state.pool, &state.jwt, token).await?;
    let params = query_params(uri.query())?;
    let query = params.get("q");
    let raw_kind = params.get("type");
    let kind = raw_kind.and_then(|kind| EntryType::parse(kind));
    let mut errors = Vec::new();
    if query.is_none() {
        errors.push("Field required");
    }
    if raw_kind.is_some() && kind.is_none() {
        errors.push("Input should be 'anime', 'manga', 'game', 'series' or 'movie'");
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
    state
        .catalog_limit
        .check_user(rate_limit::Route::Search, user)?;
    let mut response = state.catalog.search(query, kind).await;
    if kind.is_some() {
        response
            .results
            .sort_by_cached_key(|item| item.title.to_lowercase());
    }
    Ok(Json(response))
}

/// Portada o fondo de una serie o película. Las direcciones las da la API en `cover_image` y
/// `banner_image`; no se construyen a mano.
#[utoipa::path(
    get, path = "/api/v1/external/images/{group}/{id}/{signature}/{file}", tag = "external",
    params(
        ("group" = String, Path), ("id" = String, Path),
        ("signature" = String, Path), ("file" = String, Path)
    ),
    responses(
        (status = 200, description = "OK", content_type = "image/webp", body = [u8]),
        (status = 404, description = "Imagen no encontrada", body = ErrorBody),
        (status = 503, description = "El catálogo no responde", body = ErrorBody),
    )
)]
async fn catalog_image(
    State(state): State<AppState>,
    Path((group, id, signature, file)): Path<(String, String, String, String)>,
) -> Result<impl IntoResponse, ApiError> {
    let image = state
        .catalog
        .images
        .load(&group, &id, &signature, &file)
        .await?;
    let headers = [
        (header::CONTENT_TYPE, "image/webp"),
        (header::CACHE_CONTROL, "public, max-age=2592000"),
    ];
    Ok((headers, image))
}

#[utoipa::path(
    get, path = "/api/v1/external/games/playtime", tag = "external",
    security(("bearer" = [])),
    params(
        ("title" = String, Query, min_length = 1)
    ),
    responses(
        (status = 200, description = "OK", body = GamePlaytime),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn game_playtime(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Json<GamePlaytime>, ApiError> {
    let token = bearer_token(&headers)?;
    let user = authenticate_read(&state.pool, &state.jwt, token).await?;
    let params = query_params(uri.query())?;
    let title = python_trim(
        params
            .get("title")
            .ok_or_else(|| ApiError::Invalid("Field required".into()))?,
    );
    if title.is_empty() {
        return Err(ApiError::BadRequest("El título del juego es obligatorio"));
    }
    state
        .catalog_limit
        .check_user(rate_limit::Route::Playtime, user)?;
    let response = state.catalog.playtime(title).await;
    Ok(Json(response))
}

#[utoipa::path(
    post, path = "/api/v1/recommendations/generate", tag = "recommendations",
    security(("bearer" = [])),
    request_body = recommendation_service::Request,
    responses(
        (status = 200, description = "OK", body = recommendation_service::Response),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 502, description = "Respuesta inesperada del proveedor", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = openapi::AiUnavailable),
    )
)]
async fn generate_recommendations(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<recommendation_service::Response>, ApiError> {
    let Admitted { body, permit } = body;
    let user = web_user(&state, &headers).await?;
    ai_quota::check_budget(&state.pool, user).await?;
    let llm = completion_client(&state).await?;
    let request = recommendation_service::Request::parse(strict_json(&headers, &body)?)?;
    drop((body, permit));
    recommendation_service::generate(&state.pool, llm, &state.catalog, user, request)
        .await
        .map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/discover/youtube/analyze", tag = "discover",
    security(("bearer" = [])),
    request_body = openapi::YoutubeAnalysisRequest,
    responses(
        (status = 200, description = "OK", body = youtube_service::Response),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = openapi::AiUnavailable),
    )
)]
async fn analyze_youtube(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<youtube_service::Response>, ApiError> {
    let Admitted { body, permit } = body;
    let user = web_user(&state, &headers).await?;
    ai_quota::check_budget(&state.pool, user).await?;
    let client = YoutubeClient::from_env()?;
    let llm = JsonLlm::bedrock_default_chain().await;
    let channels = youtube_service::channels(&strict_json(&headers, &body)?)?;
    drop((body, permit));
    youtube_service::analyze(&state.pool, client, &llm, user, channels)
        .await
        .map(Json)
}

// Rutas públicas de descubrimiento: no leen `Authorization` ni usan la base de datos, así
// que la respuesta es la misma para todos y puede guardarse en cachés compartidas.
#[utoipa::path(
    get, path = "/api/v1/discover/anime-season", tag = "discover",
    params(openapi::AnimeQuery),
    responses(
        (status = 200, description = "OK", body = crate::discover_service::AnimeSeasonResponse),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = ErrorBody),
    )
)]
async fn discover_anime_season(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
) -> Result<Response, ApiError> {
    let params = query_params(uri.query())?;
    let period = SeasonPeriod::parse(params.get("period").map(String::as_str))?;
    Ok(public_json(state.discover.anime_season(period).await?))
}

#[utoipa::path(
    get, path = "/api/v1/discover/manga", tag = "discover",
    params(openapi::MangaQuery),
    responses(
        (status = 200, description = "OK", body = crate::discover_service::MangaResponse),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = ErrorBody),
    )
)]
async fn discover_manga(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
) -> Result<Response, ApiError> {
    let params = query_params(uri.query())?;
    let list = MangaList::parse(params.get("list").map(String::as_str))?;
    Ok(public_json(state.discover.manga(list).await?))
}

#[utoipa::path(
    get, path = "/api/v1/discover/games", tag = "discover",
    params(openapi::GamesQuery),
    responses(
        (status = 200, description = "OK", body = crate::discover_service::GamesResponse),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = ErrorBody),
    )
)]
async fn discover_games(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
) -> Result<Response, ApiError> {
    let params = query_params(uri.query())?;
    let window = GameWindow::parse(params.get("window").map(String::as_str))?;
    Ok(public_json(state.discover.games(window).await?))
}

#[utoipa::path(
    get, path = "/api/v1/discover/releases", tag = "discover",
    params(openapi::ReleasesQuery),
    responses(
        (status = 200, description = "OK", body = listing_service::ReleasesResponse),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = ErrorBody),
    )
)]
async fn discover_releases(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
) -> Result<Response, ApiError> {
    let params = query_params(uri.query())?;
    let kind = listing_service::screen_type(params.get("type").map(String::as_str))?;
    let period = SeasonPeriod::parse(params.get("period").map(String::as_str))?;
    let releases = state
        .catalog
        .releases(kind, period, chrono::Utc::now())
        .await?;
    Ok(public_json(releases))
}

fn public_json<T: Serialize>(body: T) -> Response {
    ([(header::CACHE_CONTROL, "public, max-age=300")], Json(body)).into_response()
}

// Capa personal de la portada: con sesión, como `/stats/overview`, y nunca guardada en cachés.
#[utoipa::path(
    get, path = "/api/v1/home/me", tag = "home",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "OK", body = home_service::HomeMe),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn home_me(State(state): State<AppState>, headers: HeaderMap) -> Result<Response, ApiError> {
    let token = bearer_token(&headers)?;
    let (body, turn) = home_service::me(&state.pool, &state.jwt, token, &state.discover).await?;
    private_json(&body, turn)
}

#[utoipa::path(
    get, path = "/api/v1/home/for-you", tag = "home",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "OK", body = home_service::ForYouResponse),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = ErrorBody),
    )
)]
async fn home_for_you(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let token = bearer_token(&headers)?;
    let (body, turn) =
        home_service::for_you(&state.pool, &state.jwt, token, &state.discover).await?;
    private_json(&body, turn)
}

/// Lo que sale de una lectura grande sigue en memoria hasta enviarlo: el turno va con ello.
fn private_json<T: Serialize>(body: &T, turn: collection_turn::Turn) -> Result<Response, ApiError> {
    let data = serde_json::to_vec(body).map_err(|_| ApiError::Internal)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, PRIVATE),
        ],
        collection_turn::send_holding(data, turn),
    )
        .into_response())
}

#[utoipa::path(
    get, path = "/api/v1/integrations/simkl", tag = "simkl",
    security(("bearer" = [])),
    responses(
        (status = 200, body = SimklStatus),
        (status = 401, body = ErrorBody),
    )
)]
async fn simkl_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SimklStatus>, ApiError> {
    let user = web_user(&state, &headers).await?;
    crate::simkl_service::status(&state.pool, user, state.simkl.is_some())
        .await
        .map(Json)
}

#[utoipa::path(
    patch, path = "/api/v1/integrations/simkl", tag = "simkl",
    security(("bearer" = [])),
    request_body = SimklSettings,
    responses(
        (status = 200, body = SimklStatus),
        (status = 401, body = ErrorBody),
        (status = 400, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
async fn simkl_configure(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<SimklStatus>, ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    let user = web_user(&state, &headers).await?;
    let service = state.simkl.as_ref().ok_or(ApiError::Unavailable(
        "La conexión con Simkl no está configurada.",
    ))?;

    let input = serde_json::from_value(strict_json(&headers, &body)?)
        .map_err(|_| ApiError::BadRequest("Petición de Simkl no válida."))?;
    service.configure(&state.pool, user, input).await.map(Json)
}

#[utoipa::path(
    delete, path = "/api/v1/integrations/simkl", tag = "simkl",
    security(("bearer" = [])),
    responses(
        (status = 204),
        (status = 401, body = ErrorBody),
        (status = 400, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
async fn simkl_disconnect(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    let service = state.simkl.as_ref().ok_or(ApiError::Unavailable(
        "La conexión con Simkl no está configurada.",
    ))?;

    service
        .disconnect(&state.pool, user)
        .await
        .map(|_| StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/integrations/simkl/authorize", tag = "simkl",
    security(("bearer" = [])),
    responses(
        (status = 200, body = SimklAuthorizeResponse),
        (status = 401, body = ErrorBody),
        (status = 400, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
        (status = 503, body = ErrorBody),
        (status = 429, body = ErrorBody),
    )
)]
async fn simkl_authorize(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
) -> Result<Json<SimklAuthorizeResponse>, ApiError> {
    let user = web_user(&state, &headers).await?;
    let service = state.simkl.as_ref().ok_or(ApiError::Unavailable(
        "La conexión con Simkl no está configurada.",
    ))?;
    state
        .simkl_limit
        .check(rate_limit::Route::Simkl, client_host(peer, client))?;

    service.authorize(&state.pool, user).await.map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/integrations/simkl/callback", tag = "simkl",
    security(("bearer" = [])),
    request_body = SimklCallback,
    responses(
        (status = 200, body = SimklStatus),
        (status = 401, body = ErrorBody),
        (status = 400, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
        (status = 503, body = ErrorBody),
        (status = 429, body = ErrorBody),
    )
)]
async fn simkl_callback(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<SimklStatus>, ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    let user = web_user(&state, &headers).await?;
    let service = state.simkl.as_ref().ok_or(ApiError::Unavailable(
        "La conexión con Simkl no está configurada.",
    ))?;
    state
        .simkl_limit
        .check(rate_limit::Route::Simkl, client_host(peer, client))?;
    let input = serde_json::from_value(strict_json(&headers, &body)?)
        .map_err(|_| ApiError::BadRequest("Petición de Simkl no válida."))?;
    service.callback(&state.pool, user, input).await.map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/integrations/simkl/preview", tag = "simkl",
    security(("bearer" = [])),
    responses(
        (status = 200, body = SimklPreview),
        (status = 401, body = ErrorBody),
        (status = 400, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
        (status = 503, body = ErrorBody),
        (status = 429, body = ErrorBody),
    )
)]
async fn simkl_preview(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
) -> Result<Json<SimklPreview>, ApiError> {
    let user = web_user(&state, &headers).await?;
    let service = state.simkl.as_ref().ok_or(ApiError::Unavailable(
        "La conexión con Simkl no está configurada.",
    ))?;
    state
        .simkl_limit
        .check(rate_limit::Route::Simkl, client_host(peer, client))?;

    let _turn = collection_turn::simkl().await?;
    service.preview(&state.pool, user).await.map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/integrations/simkl/import", tag = "simkl",
    security(("bearer" = [])),
    request_body = SimklImport,
    responses(
        (status = 200, body = SimklImportResult),
        (status = 401, body = ErrorBody),
        (status = 400, body = ErrorBody),
        (status = 409, body = ErrorBody),
        (status = 502, body = ErrorBody),
        (status = 503, body = ErrorBody),
        (status = 429, body = ErrorBody),
    )
)]
async fn simkl_import(
    State(state): State<AppState>,
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    client: Option<Extension<ClientHost>>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<SimklImportResult>, ApiError> {
    let Admitted {
        body,
        permit: _permit,
    } = body;
    let user = web_user(&state, &headers).await?;
    let service = state.simkl.as_ref().ok_or(ApiError::Unavailable(
        "La conexión con Simkl no está configurada.",
    ))?;
    state
        .simkl_limit
        .check(rate_limit::Route::Simkl, client_host(peer, client))?;
    let input = serde_json::from_value(strict_json(&headers, &body)?)
        .map_err(|_| ApiError::BadRequest("Petición de Simkl no válida."))?;
    let _turn = collection_turn::simkl().await?;
    service.import(&state.pool, user, input).await.map(Json)
}

/// Autentica sin guardar nada y devuelve la conexión al pool. Es para las rutas que después
/// llaman a un proveedor externo: si la retuvieran, un proveedor lento agotaría el pool.
async fn authenticate_read(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<Uuid, ApiError> {
    let mut tx = pool.begin().await?;
    let user = authenticate(&mut tx, jwt, token).await?;
    tx.rollback().await?;
    Ok(user.id)
}

async fn web_user(state: &AppState, headers: &HeaderMap) -> Result<Uuid, ApiError> {
    let token = bearer_token(headers)?;
    authenticate_jwt(&mut *state.pool.acquire().await?, &state.jwt, token).await
}

#[utoipa::path(
    get,path="/api/v1/ai/listings",tag="ai",
    security(("bearer"=[])),
    params(
        ("type"=EntryType, Query),
        ("source"=Option<crate::listing_service::ListingSource>, Query,nullable=false,description="Por defecto, catalog"),
        ("status"=Option<crate::entry_repository::EntryStatus>, Query,nullable=false),
        ("year"=Option<i32>, Query,nullable=false,description="Obligatorio en el catálogo"),
        ("season"=Option<crate::season::Season>, Query,nullable=false),
        ("month"=Option<u32>, Query,nullable=false, minimum=1,maximum=12),
        ("genre"=Option<String>, Query,nullable=false),
        ("page"=Option<usize>, Query,nullable=false, minimum=1,description="Por defecto, 1. Máximo de 50 en el catálogo")
    ),
    responses(
        (status=200,description="Catálogo por popularidad o colección por nota",body=ListingPage),
        (status=401,description="Sesión ausente o inválida",body=ErrorBody),
        (status=422,description="Filtros no válidos",body=ErrorBody),
        (status=429,description="Demasiadas consultas",body=ErrorBody),
        (status=503,description="Catálogo no disponible",body=ErrorBody)
    )
)]
async fn listings(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let user = web_user(&state, &headers).await?;
    let mut params =
        query_params(uri.query()).map_err(|_| ApiError::Invalid("Consulta no válida.".into()))?;
    let page = params
        .remove("page")
        .map(|v| v.parse::<usize>())
        .transpose()
        .map_err(|_| ApiError::Invalid("Página no válida.".into()))?
        .unwrap_or(1);
    let query = serde_urlencoded::to_string(params).map_err(|_| ApiError::Internal)?;
    let q: ListingQuery = serde_urlencoded::from_str(&query)
        .map_err(|_| ApiError::Invalid("Indica un tipo válido y revisa los filtros.".into()))?;
    state
        .catalog_limit
        .check_user(rate_limit::Route::Listings, user)?;
    let result = state.catalog.listing(&state.pool, user, &q, page).await?;
    Ok(([(header::CACHE_CONTROL, "private, no-store")], Json(result)))
}

#[utoipa::path(
    post, path = "/api/v1/ai/chat", tag = "ai",
    security(("bearer" = [])),
    request_body(content = glyphai_input::ChatRequest, description = "Máximo de 100 000 caracteres entre todos los mensajes."),
    responses(
        (status = 200, description = "Eventos SSE con el id de conversación, texto, herramientas, propuestas o listados y cierre [DONE] o error", body = String, content_type = "text/event-stream"),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = openapi::AiUnavailable),
    )
)]
async fn glyphai_chat(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Response, ApiError> {
    let Admitted { body, permit } = body;
    let user = web_user(&state, &headers).await?;
    ai_quota::check_budget(&state.pool, user).await?;
    let request = glyphai_input::ChatRequest::parse(&strict_json(&headers, &body)?)?;
    drop((body, permit));
    let body =
        glyphai_service::chat(state.pool, state.chat_llm, user, request, state.catalog).await?;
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

#[utoipa::path(
    get, path = "/api/v1/ai/conversations", tag = "ai",
    security(("bearer" = [])),
    params(openapi::ConversationQuery),
    responses(
        (status = 200, description = "OK", body = conversation_service::Page),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn glyphai_list(
    State(state): State<AppState>,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
) -> Result<Json<conversation_service::Page>, ApiError> {
    let user = web_user(&state, &headers).await?;
    let (page, limit) = glyphai_input::pagination(&query_params(uri.query())?)?;
    conversation_service::list(&state.pool, user, page, limit)
        .await
        .map(Json)
}

#[utoipa::path(
    get, path = "/api/v1/ai/conversations/{conversation_id}", tag = "ai",
    security(("bearer" = [])),
    params(
        ("conversation_id" = Uuid, Path)
    ),
    responses(
        (status = 200, description = "OK", body = conversation_service::Detail),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn glyphai_detail(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let user = web_user(&state, &headers).await?;
    let id = device_uuid(&id)?;
    let turn = collection_turn::read().await?;
    let detail = conversation_service::detail(&state.pool, user, id).await?;
    private_json(&detail, turn)
}

#[utoipa::path(
    delete, path = "/api/v1/ai/conversations/{conversation_id}", tag = "ai",
    security(("bearer" = [])),
    params(
        ("conversation_id" = Uuid, Path)
    ),
    responses(
        (status = 204, description = "Sin contenido"),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn glyphai_delete(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let user = web_user(&state, &headers).await?;
    conversation_service::delete(&state.pool, user, device_uuid(&id)?).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/ai/conversations/{conversation_id}/proposals/{proposal_id}/save", tag = "ai",
    security(("bearer" = [])),
    params(
        ("conversation_id" = Uuid, Path),
        ("proposal_id" = Uuid, Path)
    ),
    responses(
        (status = 200, description = "OK", body = Proposal),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 409, description = "Conflicto con el estado actual", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
async fn glyphai_save_proposal(
    State(state): State<AppState>,
    Path((conversation, proposal)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Json<Proposal>, ApiError> {
    decide_proposal(&state, &headers, &conversation, &proposal, true).await
}

#[utoipa::path(
    post, path = "/api/v1/ai/conversations/{conversation_id}/proposals/{proposal_id}/discard", tag = "ai",
    security(("bearer" = [])),
    params(
        ("conversation_id" = Uuid, Path),
        ("proposal_id" = Uuid, Path)
    ),
    responses(
        (status = 200, description = "OK", body = Proposal),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 409, description = "Conflicto con el estado actual", body = ErrorBody),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
    )
)]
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
    let user = web_user(state, headers).await?;
    let (conversation, proposal) = (device_uuid(conversation)?, device_uuid(proposal)?);
    glyphai_proposals::decide(&state.pool, user, conversation, proposal, save)
        .await
        .map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/ai/recommendations", tag = "ai",
    security(("bearer" = [])),
    request_body = openapi::GenerateChatRecommendationsRequest,
    responses(
        (status = 200, description = "OK", body = openapi::GenerateChatRecommendationsResponse),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 502, description = "Respuesta inesperada del proveedor", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = openapi::AiUnavailable),
    )
)]
async fn glyphai_recommendations(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<glyphai_service::WithConversation<recommendation_service::Response>>, ApiError> {
    let Admitted { body, permit } = body;
    let user = web_user(&state, &headers).await?;
    ai_quota::check_budget(&state.pool, user).await?;
    let llm = completion_client(&state).await?;
    let (kind, id) = {
        let body = strict_json(&headers, &body)?;
        let fields = recommendation_service::body_object(&body)?;
        glyphai_input::combine(
            recommendation_service::Request::chat_kind(fields.get("type")),
            glyphai_input::conversation_id(fields.get("conversation_id")),
        )?
    };
    drop((body, permit));
    glyphai_service::recommendations(&state.pool, llm, &state.catalog, user, id, kind)
        .await
        .map(Json)
}

#[utoipa::path(
    post, path = "/api/v1/ai/youtube", tag = "ai",
    security(("bearer" = [])),
    request_body = openapi::GenerateChatYoutubeRequest,
    responses(
        (status = 200, description = "OK", body = openapi::GenerateChatYoutubeResponse),
        (status = 400, description = "Petición mal formada", body = ErrorBody),
        (status = 401, description = "Credenciales no válidas o ausentes", body = ErrorBody),
        (status = 404, description = "Recurso no encontrado", body = ErrorBody),
        (status = 413, description = "Cuerpo demasiado grande", body = String, content_type = "text/plain"),
        (status = 422, description = "Datos no válidos", body = ErrorBody),
        (status = 429, description = "Límite de peticiones alcanzado", body = ErrorBody),
        (status = 500, description = "Error interno", body = ErrorBody),
        (status = 503, description = "Servicio no disponible", body = openapi::AiUnavailable),
    )
)]
async fn glyphai_youtube(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Admitted<Bytes>,
) -> Result<Json<glyphai_service::WithConversation<youtube_service::Response>>, ApiError> {
    let Admitted { body, permit } = body;
    let user = web_user(&state, &headers).await?;
    ai_quota::check_budget(&state.pool, user).await?;
    let client = YoutubeClient::from_env()?;
    let llm = JsonLlm::bedrock_default_chain().await;
    let (channels, id) = {
        let body = strict_json(&headers, &body)?;
        let fields = recommendation_service::body_object(&body)?;
        glyphai_input::combine(
            youtube_service::channels(&body),
            glyphai_input::conversation_id(fields.get("conversation_id")),
        )?
    };
    drop((body, permit));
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
    check_json_values(body)?;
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
    check_json_values(text.as_bytes())?;
    serde_json::from_str(&text).map_err(|_| ApiError::Invalid("JSON decode error".into()))
}

/// Cuenta, fuera de las cadenas, lo que precede a cada valor. Va antes de interpretar.
fn check_json_values(text: &[u8]) -> Result<(), ApiError> {
    let (mut values, mut quoted, mut escaped) = (0, false, false);
    for &byte in text {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b'{' | b'[' | b',' if !quoted => values += 1,
            _ => {}
        }
    }
    if values > MAX_JSON_VALUES {
        return Err(ApiError::Invalid(
            "El JSON tiene demasiados elementos".into(),
        ));
    }
    Ok(())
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
mod json_limit_tests {
    use super::*;

    #[test]
    fn counts_values_outside_strings() {
        let commas = ",".repeat(MAX_JSON_VALUES + 1);
        let text = format!(r#"{{"a":"\"{commas}","b":"\\"}}"#);
        assert!(check_json_values(text.as_bytes()).is_ok());
        let dense = format!("[{}0]", "0,".repeat(MAX_JSON_VALUES));
        assert!(check_json_values(dense.as_bytes()).is_err());
        // Una barra invertida escapada no alarga la cadena.
        let after = format!(r#"["\\"{}]"#, ",0".repeat(MAX_JSON_VALUES));
        assert!(check_json_values(after.as_bytes()).is_err());
    }
}

#[cfg(test)]
#[path = "discover_http_tests.rs"]
mod discover_tests;

#[cfg(test)]
#[path = "home_http_tests.rs"]
mod home_tests;

#[cfg(test)]
#[path = "http_api_tests.rs"]
mod api_tests;
