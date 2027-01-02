//! API Rust de GlyphLog, compatible con PostgreSQL y el contrato existente.

#![forbid(unsafe_code)]

mod account_data_repository;
mod account_data_service;
mod account_export;
mod account_input;
mod account_service;
mod ai_quota;
mod auth;
mod auth_repository;
mod avatar;
mod catalog_clients;
mod catalog_image;
mod catalog_queue;
mod chat_bedrock;
mod collection;
mod collection_service;
mod collection_turn;
mod comment_repository;
mod comment_service;
mod community;
mod conversation_repository;
mod conversation_service;
mod cover;
mod details_service;
mod device_repository;
mod device_service;
mod discover_cache;
mod discover_clients;
#[cfg(test)]
mod discover_fixtures;
mod discover_service;
mod entry_form;
mod entry_repository;
mod entry_service;
mod error;
mod external_search;
mod feedback_repository;
mod feedback_service;
mod for_you;
mod forum;
mod forum_repository;
mod forum_service;
mod friend_repository;
mod friend_service;
mod glyphai_input;
mod glyphai_prompt;
mod glyphai_proposals;
mod glyphai_service;
mod glyphai_tools;
mod google_auth;
mod mail_repository;
mod mail_service;
mod moderation_repository;
mod moderation_service;
pub use mail_service::Mailer;
mod home_repository;
mod home_service;
mod http;
mod image_upload;
mod import_db_error;
mod import_file;
mod import_input;
mod import_service;
#[cfg(test)]
mod limits_tests;
mod list_repository;
mod list_service;
mod listing_anilist;
mod listing_service;
mod listing_tool;
mod llm;
mod openapi;
mod password_service;
mod profile_repository;
mod profile_service;
mod progress;
mod progress_history;
mod progress_history_cursor;
mod progress_history_repository;
mod proxy_headers;
mod rate_limit;
mod recommendation_service;
mod season;
mod session_repository;
mod session_service;
mod simkl_repository;
mod simkl_service;
pub use session_service::run_cleanup as run_session_cleanup;
pub use simkl_service::run_simkl;
mod stats_repository;
mod stats_service;
#[cfg(test)]
mod support_tests;
mod title_match;
mod trakt_client;
mod turnstile;
mod work;
mod work_clients;
mod works_repository;
mod youtube_client;
mod youtube_service;
mod youtube_transcript;

use axum::{Router, http::HeaderValue};
use jsonwebtoken::Algorithm;
use sqlx::PgPool;

pub use http::openapi_json;
pub use proxy_headers::with_proxy_headers;

/// Configuración de la emisión de JWT, las cuotas de cuenta y el inicio de sesión con Google.
pub struct AccountConfig {
    pub mailer: Option<std::sync::Arc<Mailer>>,
    pub access_token_expire_minutes: i64,
    pub rate_limit_register: String,
    pub rate_limit_login: String,
    /// Intentos de contraseña fallidos por cuenta, vengan de la IP que vengan.
    pub rate_limit_login_account: String,
    pub google_client_id: String,
    pub turnstile_secret: String,
    pub turnstile_hostname: String,
    pub turnstile_url: String,
    pub google_jwks_url: String,
    /// La cookie de refresco viaja con `Secure`. Se apaga en desarrollo sobre http.
    pub refresh_cookie_secure: bool,
    /// Días que dura la sesión desde el último uso (RF-5: 90).
    pub refresh_ttl_days: i64,
    /// Segundos de gracia para dos pestañas que renuevan a la vez (RF-5: 60).
    pub refresh_reuse_grace_seconds: i64,
    /// Cuenta que puede abrir el buzón de mensajes. Sin ella no lo abre nadie.
    pub admin_user_id: Option<uuid::Uuid>,
}

impl Default for AccountConfig {
    fn default() -> Self {
        Self {
            mailer: None,
            access_token_expire_minutes: 60,
            rate_limit_register: "3/minute".into(),
            rate_limit_login: "5/minute".into(),
            rate_limit_login_account: "10/15 minutes".into(),
            google_client_id: String::new(),
            turnstile_secret: String::new(),
            turnstile_hostname: "glyphlog.qzz.io".into(),
            turnstile_url: "https://challenges.cloudflare.com/turnstile/v0/siteverify".into(),
            google_jwks_url: google_auth::DEFAULT_JWKS_URL.into(),
            refresh_cookie_secure: true,
            refresh_ttl_days: 90,
            refresh_reuse_grace_seconds: 60,
            admin_user_id: None,
        }
    }
}

/// Construye el router con los valores por defecto de cuenta.
///
/// El pool puede iniciarse de forma diferida, sin contactar con PostgreSQL al crear el router.
///
/// ```
/// use axum::http::HeaderValue;
/// use glyphlog_api_rust::router;
/// use jsonwebtoken::Algorithm;
/// use sqlx::postgres::PgPoolOptions;
///
/// #[tokio::main(flavor = "current_thread")]
/// async fn main() -> Result<(), sqlx::Error> {
///     let pool = PgPoolOptions::new().connect_lazy("postgresql://localhost/glyphlog")?;
///     let _app = router(
///         pool,
///         "clave-documentacion-para-pruebas-locales",
///         Algorithm::HS256,
///         vec![HeaderValue::from_static("http://localhost:5173")],
///     );
///     Ok(())
/// }
/// ```
pub fn router(
    pool: PgPool,
    signing_key: &str,
    algorithm: Algorithm,
    allowed_origins: Vec<HeaderValue>,
) -> Router {
    router_with_account_config(
        pool,
        signing_key,
        algorithm,
        allowed_origins,
        AccountConfig::default(),
    )
}

/// Construye el router con la configuración de cuenta que le proporciona el servidor.
pub fn router_with_account_config(
    pool: PgPool,
    signing_key: &str,
    algorithm: Algorithm,
    allowed_origins: Vec<HeaderValue>,
    account: AccountConfig,
) -> Router {
    let sessions = session_service::SessionService::new(session_service::SessionConfig {
        cookie_secure: account.refresh_cookie_secure,
        ttl_days: account.refresh_ttl_days,
        reuse_grace_seconds: account.refresh_reuse_grace_seconds,
    });
    http::router(
        pool,
        auth::JwtVerifier::new(signing_key, algorithm),
        allowed_origins,
        account_service::AccountService::new(signing_key, algorithm, account),
        sessions,
    )
}
