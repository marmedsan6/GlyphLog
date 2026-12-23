//! Topes de peticiones a GlyphAI por usuario: uno diario para acotar el gasto en el modelo
//! y otro por minuto para que nadie agote el ritmo de Bedrock, que comparten todos.
//!
//! Cada petición que llega al modelo (un mensaje de chat, unas recomendaciones, un
//! análisis de YouTube o una importación) cuenta una vez, en ventanas móviles.

use std::{env, time::Duration};

use axum::http::StatusCode;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::error::ApiError;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const MINUTE: Duration = Duration::from_secs(60);

pub(crate) const CHAT: &str = "chat";
pub(crate) const RECOMMENDATIONS: &str = "recommendations";
pub(crate) const YOUTUBE: &str = "youtube";
pub(crate) const IMPORT: &str = "import";

/// Lee un tope del entorno: sin valor usa `default`; `0` lo desactiva.
fn limit(name: &str, default: i64) -> Option<i64> {
    match env::var(name) {
        Ok(value) => match value.trim().parse::<i64>() {
            Ok(0) => None,
            Ok(limit) if limit > 0 => Some(limit),
            _ => {
                eprintln!("{name} no es un entero positivo; se usa {default}");
                Some(default)
            }
        },
        Err(_) => Some(default),
    }
}

/// Cuenta una petición del usuario o la rechaza con 429 si ya agotó alguno de los topes.
pub(crate) async fn consume(db: &PgPool, user: Uuid, kind: &str) -> Result<(), ApiError> {
    let daily = limit("GLYPHAI_DAILY_LIMIT", 50);
    let per_minute = limit("GLYPHAI_MINUTE_LIMIT", 5);
    if daily.is_none() && per_minute.is_none() {
        return Ok(());
    }
    let mut tx = db.begin().await?;
    // Serializa las peticiones simultáneas del mismo usuario para que no se pasen del tope.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    // El diario va primero: si se agotan los dos, su espera es la que manda.
    for (window, limit, message) in [
        (DAY, daily, exhausted as fn(i64, f64) -> String),
        (MINUTE, per_minute, too_fast),
    ] {
        let Some(limit) = limit else { continue };
        let (used, wait_seconds) = usage(&mut tx, user, window).await?;
        if used >= limit {
            return Err(ApiError::Provider(
                StatusCode::TOO_MANY_REQUESTS,
                message(limit, wait_seconds.unwrap_or_default()),
            ));
        }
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

/// Peticiones del usuario en la ventana y segundos hasta que caduca la más antigua.
async fn usage(
    db: &mut PgConnection,
    user: Uuid,
    window: Duration,
) -> Result<(i64, Option<f64>), sqlx::Error> {
    sqlx::query_as(
        "SELECT count(*),
                EXTRACT(EPOCH FROM min(created_at) + make_interval(secs => $2) - now())::float8
         FROM ai_usage
         WHERE user_id = $1 AND created_at > now() - make_interval(secs => $2)",
    )
    .bind(user)
    .bind(window.as_secs_f64())
    .fetch_one(db)
    .await
}

fn too_fast(limit: i64, wait_seconds: f64) -> String {
    let seconds = wait_seconds.ceil().max(1.0) as i64;
    format!(
        "Vas muy rápido: GlyphAI admite {limit} peticiones por minuto. Espera {seconds} s y vuelve a intentarlo."
    )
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
    use super::{exhausted, too_fast};

    #[test]
    fn tells_how_many_seconds_to_wait() {
        assert_eq!(
            too_fast(5, 12.2),
            "Vas muy rápido: GlyphAI admite 5 peticiones por minuto. Espera 13 s y vuelve a intentarlo."
        );
        assert!(too_fast(5, 0.0).contains("Espera 1 s"));
    }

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
