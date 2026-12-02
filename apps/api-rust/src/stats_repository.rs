//! Lecturas de entradas y fechas para las estadísticas del usuario.

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::entry_repository::EntryType;

#[derive(sqlx::FromRow)]
pub(crate) struct EntryMetrics {
    pub(crate) kind: EntryType,
    pub(crate) status: String,
    pub(crate) rating: Option<f64>,
    pub(crate) unit: Option<String>,
    pub(crate) progress: Option<Decimal>,
}

pub(crate) async fn entries(
    db: &mut PgConnection,
    owner: Uuid,
) -> Result<Vec<EntryMetrics>, sqlx::Error> {
    sqlx::query_as(
        "SELECT type AS kind, status::text, rating::float8, progress_unit::text AS unit,
                current_progress AS progress
         FROM entries WHERE user_id = $1",
    )
    .bind(owner)
    .fetch_all(db)
    .await
}

pub(crate) async fn months(
    db: &mut PgConnection,
    owner: Uuid,
    cutoff: DateTime<Utc>,
) -> Result<Vec<(String, i64)>, sqlx::Error> {
    // PostgreSQL aplica la zona de la sesión a to_char y al cast a date de la racha.
    sqlx::query_as(
        "SELECT to_char(created_at, 'YYYY-MM') AS month, count(*)
         FROM entries WHERE user_id = $1 AND created_at >= $2
         GROUP BY month ORDER BY month",
    )
    .bind(owner)
    .bind(cutoff)
    .fetch_all(db)
    .await
}

pub(crate) async fn event_dates(
    db: &mut PgConnection,
    owner: Uuid,
) -> Result<Vec<NaiveDate>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT DISTINCT date(p.recorded_at) AS event_date
         FROM progress_events p JOIN entries e ON e.id = p.entry_id
         WHERE e.user_id = $1 ORDER BY event_date DESC LIMIT 100",
    )
    .bind(owner)
    .fetch_all(db)
    .await
}
