//! Tope diario de peticiones a GlyphAI por usuario, para acotar el gasto en el modelo.
//!
//! Cada petición que llega al modelo (un mensaje de chat, unas recomendaciones, un
//! análisis de YouTube o una importación) cuenta una vez, en una ventana móvil de 24 h.

use std::{env, time::Duration};

use axum::http::StatusCode;
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::ApiError;

const DEFAULT_LIMIT: i64 = 50;
const WINDOW: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) const CHAT: &str = "chat";
pub(crate) const RECOMMENDATIONS: &str = "recommendations";
pub(crate) const YOUTUBE: &str = "youtube";
pub(crate) const IMPORT: &str = "import";

/// Lee `GLYPHAI_DAILY_LIMIT`: sin valor usa 50; `0` desactiva el tope.
fn limit() -> Option<i64> {
    match env::var("GLYPHAI_DAILY_LIMIT") {
        Ok(value) => match value.trim().parse::<i64>() {
            Ok(0) => None,
            Ok(limit) if limit > 0 => Some(limit),
            _ => {
                eprintln!("GLYPHAI_DAILY_LIMIT no es un entero positivo; se usa {DEFAULT_LIMIT}");
                Some(DEFAULT_LIMIT)
            }
        },
        Err(_) => Some(DEFAULT_LIMIT),
    }
}

/// Cuenta una petición del usuario o la rechaza con 429 si ya agotó el cupo.
pub(crate) async fn consume(db: &PgPool, user: Uuid, kind: &str) -> Result<(), ApiError> {
    let Some(limit) = limit() else {
        return Ok(());
    };
    let mut tx = db.begin().await?;
    // Serializa las peticiones simultáneas del mismo usuario para que no se pasen del tope.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    let (used, wait_seconds): (i64, Option<f64>) = sqlx::query_as(
        "SELECT count(*),
                EXTRACT(EPOCH FROM min(created_at) + make_interval(secs => $2) - now())::float8
         FROM ai_usage
         WHERE user_id = $1 AND created_at > now() - make_interval(secs => $2)",
    )
    .bind(user)
    .bind(WINDOW.as_secs_f64())
    .fetch_one(&mut *tx)
    .await?;
    if used >= limit {
        return Err(ApiError::Provider(
            StatusCode::TOO_MANY_REQUESTS,
            exhausted(limit, wait_seconds.unwrap_or_default()),
        ));
    }
    sqlx::query("INSERT INTO ai_usage (id, user_id, kind) VALUES ($1, $2, $3)")
        .bind(Uuid::new_v4())
        .bind(user)
        .bind(kind)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

fn exhausted(limit: i64, wait_seconds: f64) -> String {
    let minutes = (wait_seconds / 60.0).ceil().max(1.0) as i64;
    let wait = if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h", (minutes + 59) / 60)
    };
    format!(
        "Has llegado al límite de {limit} peticiones a GlyphAI en 24 horas. Podrás volver a usarlo dentro de {wait}."
    )
}

#[cfg(test)]
mod tests {
    use super::exhausted;

    #[test]
    fn tells_when_the_quota_comes_back() {
        assert_eq!(
            exhausted(50, 30.0),
            "Has llegado al límite de 50 peticiones a GlyphAI en 24 horas. Podrás volver a usarlo dentro de 1 min."
        );
        assert!(exhausted(50, 59.0 * 60.0).ends_with("dentro de 59 min."));
        assert!(exhausted(50, 61.0 * 60.0).ends_with("dentro de 2 h."));
        assert!(exhausted(50, 23.5 * 3600.0).ends_with("dentro de 24 h."));
    }
}
