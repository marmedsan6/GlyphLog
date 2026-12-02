//! Primer tramo de la API Rust de GlyphLog, compatible con PostgreSQL y el contrato existente.

#![forbid(unsafe_code)]

mod auth;
mod auth_repository;
mod collection;
mod collection_service;
mod cover;
mod entry_form;
mod entry_repository;
mod entry_service;
mod error;
mod http;
mod progress;
mod progress_history;
mod progress_history_cursor;
mod progress_history_repository;

use axum::{Router, http::HeaderValue};
use jsonwebtoken::Algorithm;
use sqlx::PgPool;

/// Construye las rutas de colección con un pool y credenciales de firma ya configurados.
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
    http::router(
        pool,
        auth::JwtVerifier::new(signing_key, algorithm),
        allowed_origins,
    )
}
