//! Consulta de eventos y persistencia del reinicio de seguimiento.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    entry_repository::{EntryType, ExternalSource, serialize_timestamp},
    progress::ProgressUnit,
};

#[derive(utoipa::ToSchema, Serialize, sqlx::FromRow)]
pub(crate) struct HistoryEvent {
    id: Uuid,
    entry_id: Uuid,
    #[schema(required)]
    pub(crate) previous_value: Option<f64>,
    pub(crate) current_value: f64,
    unit: ProgressUnit,
    #[serde(serialize_with = "serialize_timestamp")]
    pub(crate) recorded_at: DateTime<Utc>,
    #[schema(required)]
    note: Option<String>,
    source: String,
    #[schema(value_type = crate::openapi::ProgressEventType)]
    event_type: String,
    #[schema(required)]
    user_id: Option<Uuid>,
}

pub(crate) async fn list(
    db: &mut PgConnection,
    entry_id: Uuid,
    limit: i64,
    cursor: Option<DateTime<Utc>>,
) -> Result<Vec<HistoryEvent>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, entry_id, previous_value::float8 AS previous_value,
            current_value::float8 AS current_value, unit, recorded_at, note, source,
            event_type::text AS event_type, user_id
         FROM progress_events
         WHERE entry_id = $1 AND ($2::timestamptz IS NULL OR recorded_at < $2)
         ORDER BY recorded_at DESC, id DESC LIMIT $3",
    )
    .bind(entry_id)
    .bind(cursor)
    .bind(limit)
    .fetch_all(db)
    .await
}

pub(crate) async fn record_reset(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
    previous_value: Option<Decimal>,
    unit: ProgressUnit,
    note: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO progress_events
            (id, entry_id, user_id, previous_value, current_value, unit, note, source, event_type)
         VALUES ($1, $2, $3, $4, 0, $5, $6, 'web', 'reset')",
    )
    .bind(Uuid::new_v4())
    .bind(entry_id)
    .bind(user_id)
    .bind(previous_value)
    .bind(unit)
    .bind(note)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn reset_entry(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
    entry_type: EntryType,
    unit: ProgressUnit,
    total: Option<Decimal>,
) -> Result<(), sqlx::Error> {
    // Al cambiar de tipo, la temporada solo se conserva en anime y el id externo
    // solo si su origen sigue correspondiendo (anime y manga en AniList, juegos en IGDB). Entre
    // serie y película no: Trakt las numera por separado. Una película reiniciada, pendiente.
    sqlx::query(
        "UPDATE entries SET current_progress = 0, type = $3, progress_unit = $4,
            progress_total = $5,
            release_status = CASE WHEN type = $3 THEN release_status END,
            season = CASE WHEN $3 = 'anime'::entry_type THEN season END,
            external_source = CASE WHEN external_source = $6 AND (type = $3 OR $6 <> 'trakt') THEN external_source END,
            external_id = CASE WHEN external_source = $6 AND (type = $3 OR $6 <> 'trakt') THEN external_id END,
            status = CASE WHEN $3 = 'movie'::entry_type AND status <> 'dropped'
                THEN 'plan_to_watch' ELSE status END,
            updated_at = GREATEST(clock_timestamp(), updated_at + interval '1 microsecond')
         WHERE id = $1 AND user_id = $2",
    )
    .bind(entry_id)
    .bind(user_id)
    .bind(entry_type)
    .bind(unit)
    .bind(total)
    .bind(ExternalSource::for_type(entry_type).as_str())
    .execute(db)
    .await?;
    Ok(())
}
