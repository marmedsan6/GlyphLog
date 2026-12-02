//! Errores HTTP que conservan el formato `detail` consumido por los clientes.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

#[derive(Debug)]
pub(crate) enum ApiError {
    BadRequest(&'static str),
    Conflict(&'static str),
    Unauthorized(&'static str),
    NotFound,
    Invalid(String),
    Internal,
    UploadPermissions,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    detail: &'a str,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, detail) = match &self {
            Self::BadRequest(detail) => (StatusCode::BAD_REQUEST, *detail),
            Self::Conflict(detail) => (StatusCode::CONFLICT, *detail),
            Self::Unauthorized(detail) => (StatusCode::UNAUTHORIZED, *detail),
            Self::NotFound => (StatusCode::NOT_FOUND, "Entrada no encontrada"),
            Self::Invalid(detail) => (StatusCode::UNPROCESSABLE_ENTITY, detail.as_str()),
            Self::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error"),
            Self::UploadPermissions => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Error de permisos al crear directorio de uploads. Contacta al administrador.",
            ),
        };
        (status, Json(ErrorBody { detail })).into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        // Result permite propagar fallos de infraestructura sin incluir detalles SQL en el JSON.
        // Lección de Aprende Rust en https://aprenderust.dev/manejo-de-errores
        eprintln!("Error de PostgreSQL en GlyphLog: {error}");
        Self::Internal
    }
}
