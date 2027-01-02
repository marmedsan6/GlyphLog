//! Errores HTTP que conservan el formato `detail` consumido por los clientes.

use axum::{
    Json,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;

#[derive(Debug)]
pub(crate) enum ApiError {
    LinkInvalid,
    CaptchaRequired,
    GlyphAiPaused,
    GlyphAiDailyCap,
    BadRequest(&'static str),
    Forbidden(&'static str),
    Conflict(&'static str),
    EntryModified,
    Unauthorized(&'static str),
    Missing(&'static str),
    Gone(&'static str),
    Unavailable(&'static str),
    RateLimited(u64),
    NotFound,
    Invalid(String),
    Provider(StatusCode, String),
    Internal,
    UploadPermissions,
    AvatarPermissions,
    ImportParseFailed,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct ErrorBody<'a> {
    detail: &'a str,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct EntryConflict {
    detail: &'static str,
    /// Solo se envía al fallar la comprobación de expected_updated_at.
    #[schema(nullable = false)]
    code: Option<&'static str>,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        if let Self::RateLimited(seconds) = self {
            let detail = format!("Demasiadas peticiones. Intenta de nuevo en {seconds} segundos.");
            return (
                StatusCode::TOO_MANY_REQUESTS,
                [(header::RETRY_AFTER, seconds.to_string())],
                Json(ErrorBody { detail: &detail }),
            )
                .into_response();
        }
        let (status, detail) = match &self {
            Self::LinkInvalid => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"code":"link_invalid","detail":"El enlace no es válido o ha caducado."}))).into_response(),
            Self::CaptchaRequired => return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"code":"captcha_required","detail":"Para seguir, comprueba que eres una persona."}))).into_response(),
            Self::GlyphAiPaused => return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(
                    serde_json::json!({"detail": crate::ai_quota::PAUSED, "code":"glyphai_paused"}),
                ),
            )
                .into_response(),
            Self::GlyphAiDailyCap => (StatusCode::TOO_MANY_REQUESTS, crate::ai_quota::DAILY_CAPPED),
            Self::BadRequest(detail) => (StatusCode::BAD_REQUEST, *detail),
            Self::Forbidden(detail) => (StatusCode::FORBIDDEN, *detail),
            Self::EntryModified => return (
                StatusCode::CONFLICT,
                Json(EntryConflict {
                    code: Some("entry_modified"),
                    detail: "La entrada ha cambiado desde que la abriste. Recárgala antes de volver a guardar.",
                }),
            ).into_response(),
            Self::Conflict(detail) => (StatusCode::CONFLICT, *detail),
            Self::Unauthorized(detail) => (StatusCode::UNAUTHORIZED, *detail),
            Self::Missing(detail) => (StatusCode::NOT_FOUND, *detail),
            Self::Gone(detail) => (StatusCode::GONE, *detail),
            Self::Unavailable(detail) => (StatusCode::SERVICE_UNAVAILABLE, *detail),
            Self::RateLimited(_) => unreachable!(),
            Self::NotFound => (StatusCode::NOT_FOUND, "Entrada no encontrada"),
            Self::Invalid(detail) => (StatusCode::UNPROCESSABLE_ENTITY, detail.as_str()),
            Self::Provider(status, detail) => (*status, detail.as_str()),
            Self::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error"),
            Self::ImportParseFailed => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Error interno al procesar la importación",
            ),
            Self::UploadPermissions => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Error de permisos al crear directorio de uploads. Contacta al administrador.",
            ),
            Self::AvatarPermissions => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Error de permisos al crear directorio de avatares. Contacta al administrador.",
            ),
        };
        (status, Json(ErrorBody { detail })).into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        // Result permite propagar fallos de infraestructura sin incluir detalles SQL en el JSON.
        // Lección de Aprende Rust en https://aprenderust.dev/manejo-de-errores
        // PostgreSQL no guarda el carácter NUL (ni en texto ni en JSON): es un dato no válido.
        if error
            .as_database_error()
            .and_then(|database| database.code())
            .is_some_and(|code| code == "22021" || code == "22P05")
        {
            return Self::Invalid("El texto no puede contener el carácter NUL".into());
        }
        // El detalle de PostgreSQL puede incluir direcciones o credenciales de la fila.
        let code = error.as_database_error().and_then(|db| db.code());
        eprintln!(
            "Error de PostgreSQL en GlyphLog: {}",
            code.as_deref().unwrap_or("sin SQLSTATE")
        );
        Self::Internal
    }
}
