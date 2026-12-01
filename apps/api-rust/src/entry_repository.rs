//! Acceso a entradas e historial en el esquema de PostgreSQL creado por Alembic.

use chrono::{DateTime, SecondsFormat, Timelike, Utc};
use rust_decimal::Decimal;
use serde::{Serialize, Serializer};
use sqlx::{PgConnection, types::Json};
use uuid::Uuid;

use crate::progress::{ProgressUnit, ProgressUpdate};

#[derive(Serialize, sqlx::Type, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "entry_status", rename_all = "snake_case")]
pub(crate) enum EntryStatus {
    Watching,
    Completed,
    OnHold,
    Dropped,
    PlanToWatch,
}

#[derive(Serialize, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "entry_type", rename_all = "snake_case")]
enum EntryType {
    Anime,
    Manga,
    Game,
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct Entry {
    id: Uuid,
    user_id: Uuid,
    title: String,
    r#type: EntryType,
    pub(crate) status: EntryStatus,
    #[serde(serialize_with = "serialize_number")]
    rating: Option<Decimal>,
    year: Option<i32>,
    notes: Option<String>,
    cover_image: Option<String>,
    genres: Option<Json<Vec<String>>>,
    // Option distingue una entrada sin seguimiento de una entrada con progreso igual a cero.
    // Lección de Aprende Rust en https://aprenderust.dev/option
    pub(crate) progress_unit: Option<ProgressUnit>,
    #[serde(serialize_with = "serialize_number")]
    pub(crate) progress_total: Option<Decimal>,
    #[serde(serialize_with = "serialize_number")]
    pub(crate) current_progress: Option<Decimal>,
    pub(crate) has_history: bool,
    #[serde(serialize_with = "serialize_timestamp")]
    created_at: DateTime<Utc>,
    #[serde(serialize_with = "serialize_timestamp")]
    updated_at: DateTime<Utc>,
}

const OWNED_ENTRY: &str = "
    SELECT e.id, e.user_id, e.title, e.type, e.status, e.rating, e.year, e.notes,
        e.cover_image, NULLIF(e.genres::jsonb, 'null'::jsonb) AS genres,
        e.progress_unit, e.progress_total, e.current_progress,
        EXISTS (SELECT 1 FROM progress_events p WHERE p.entry_id = e.id) AS has_history,
        e.created_at, e.updated_at
    FROM entries e WHERE e.id = $1 AND e.user_id = $2";

pub(crate) async fn find_owned(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
) -> Result<Option<Entry>, sqlx::Error> {
    sqlx::query_as(OWNED_ENTRY)
        .bind(entry_id)
        .bind(user_id)
        .fetch_optional(db)
        .await
}

pub(crate) async fn lock_owned(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
) -> Result<Option<Entry>, sqlx::Error> {
    // El bloqueo evita que dos solicitudes registren el mismo valor previo simultáneamente.
    sqlx::query_as(&format!("{OWNED_ENTRY} FOR UPDATE OF e"))
        .bind(entry_id)
        .bind(user_id)
        .fetch_optional(db)
        .await
}

pub(crate) async fn record_progress(
    db: &mut PgConnection,
    entry: &Entry,
    unit: ProgressUnit,
    update: &ProgressUpdate,
    new_value: Decimal,
    source: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO progress_events
            (id, entry_id, user_id, previous_value, current_value, unit, note, source, event_type)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'update')",
    )
    .bind(Uuid::new_v4())
    .bind(entry.id)
    .bind(entry.user_id)
    .bind(entry.current_progress)
    .bind(new_value)
    .bind(unit)
    .bind(update.note.as_deref())
    .bind(source)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn update_progress(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
    new_value: Decimal,
    status: EntryStatus,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE entries SET current_progress = $3, status = $4, updated_at = now()
         WHERE id = $1 AND user_id = $2",
    )
    .bind(entry_id)
    .bind(user_id)
    .bind(new_value)
    .bind(status)
    .execute(db)
    .await?;
    Ok(())
}

fn serialize_number<S: Serializer>(
    value: &Option<Decimal>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    // El dominio usa decimales y el contrato HTTP los entrega como números JSON.
    value.as_ref().map(Decimal::as_f64).serialize(serializer)
}

fn serialize_timestamp<S: Serializer>(
    value: &DateTime<Utc>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let precision = if value.nanosecond() == 0 {
        SecondsFormat::Secs
    } else {
        SecondsFormat::Micros
    };
    serializer.serialize_str(&value.to_rfc3339_opts(precision, true))
}
