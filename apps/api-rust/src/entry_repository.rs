//! Acceso a entradas e historial en el esquema de PostgreSQL creado por Alembic.

use chrono::{DateTime, SecondsFormat, Timelike, Utc};
use rust_decimal::Decimal;
use serde::{Serialize, Serializer};
use sqlx::{Encode, PgConnection, PgPool, Postgres, QueryBuilder, Type, types::Json};
use uuid::Uuid;

use crate::{
    collection::{EntryCreate, EntryUpdate, ListQuery, SortField, SortOrder},
    progress::{ProgressUnit, ProgressUpdate},
};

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

#[derive(Serialize, sqlx::Type, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "entry_type", rename_all = "snake_case")]
pub(crate) enum EntryType {
    Anime,
    Manga,
    Game,
}

impl EntryType {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "anime" => Some(Self::Anime),
            "manga" => Some(Self::Manga),
            "game" => Some(Self::Game),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Anime => "anime",
            Self::Manga => "manga",
            Self::Game => "game",
        }
    }

    pub(crate) fn fixed_unit(self) -> ProgressUnit {
        match self {
            Self::Anime => ProgressUnit::Episodes,
            Self::Manga => ProgressUnit::Chapters,
            Self::Game => ProgressUnit::Hours,
        }
    }
}

impl EntryStatus {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Watching => "watching",
            Self::Completed => "completed",
            Self::OnHold => "on_hold",
            Self::Dropped => "dropped",
            Self::PlanToWatch => "plan_to_watch",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "watching" => Some(Self::Watching),
            "completed" => Some(Self::Completed),
            "on_hold" => Some(Self::OnHold),
            "dropped" => Some(Self::Dropped),
            "plan_to_watch" => Some(Self::PlanToWatch),
            _ => None,
        }
    }
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct Entry {
    pub(crate) id: Uuid,
    user_id: Uuid,
    pub(crate) title: String,
    pub(crate) r#type: EntryType,
    pub(crate) status: EntryStatus,
    #[serde(serialize_with = "serialize_number")]
    pub(crate) rating: Option<Decimal>,
    year: Option<i32>,
    notes: Option<String>,
    cover_image: Option<String>,
    pub(crate) genres: Option<Json<Vec<String>>>,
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

pub(crate) async fn enrich_owned(
    db: &mut PgConnection,
    user_id: Uuid,
    entry_id: Uuid,
    update: EntryUpdate,
) -> Result<(), sqlx::Error> {
    if let Some(entry) = find_owned(db, entry_id, user_id).await? {
        modify_entry(db, &entry, update).await?;
    }
    Ok(())
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct EntryListItem {
    pub(crate) id: Uuid,
    pub(crate) title: String,
    pub(crate) r#type: EntryType,
    pub(crate) status: EntryStatus,
    #[serde(serialize_with = "serialize_number")]
    pub(crate) rating: Option<Decimal>,
    cover_image: Option<String>,
    genres: Option<Json<Vec<String>>>,
    progress_unit: Option<ProgressUnit>,
    #[serde(serialize_with = "serialize_number")]
    pub(crate) progress_total: Option<Decimal>,
    #[serde(serialize_with = "serialize_number")]
    pub(crate) current_progress: Option<Decimal>,
    #[serde(serialize_with = "serialize_timestamp")]
    created_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
pub(crate) struct ChatEntry {
    pub(crate) title: String,
    pub(crate) r#type: EntryType,
    pub(crate) status: EntryStatus,
    pub(crate) genres: Option<Json<Vec<String>>>,
    pub(crate) rating: Option<Decimal>,
    pub(crate) year: Option<i32>,
    pub(crate) current_progress: Option<Decimal>,
    pub(crate) progress_total: Option<Decimal>,
    pub(crate) notes: Option<String>,
}

pub(crate) async fn chat_entries(db: &PgPool, user: Uuid) -> sqlx::Result<Vec<ChatEntry>> {
    sqlx::query_as(
        "SELECT title, type, status, NULLIF(genres::jsonb, 'null'::jsonb) AS genres, rating,
                year, current_progress, progress_total, notes
         FROM entries WHERE user_id = $1 ORDER BY created_at DESC",
    )
    .bind(user)
    .fetch_all(db)
    .await
}

#[derive(sqlx::FromRow)]
pub(crate) struct RecommendationEntry {
    pub(crate) title: String,
    pub(crate) r#type: EntryType,
    pub(crate) status: EntryStatus,
    pub(crate) rating: Option<Decimal>,
    pub(crate) genres: Option<Json<Vec<String>>>,
}

pub(crate) async fn recommendation_entries(
    db: &PgPool,
    user_id: Uuid,
) -> Result<Vec<RecommendationEntry>, sqlx::Error> {
    sqlx::query_as(
        "SELECT title, type, status, rating, NULLIF(genres::jsonb, 'null'::jsonb) AS genres
         FROM entries WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}

pub(crate) async fn youtube_collection_titles(
    db: &PgPool,
    user_id: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    // FastAPI compara la cadena "desc" con un enum y toma la rama ascendente.
    sqlx::query_scalar(
        "SELECT title FROM entries WHERE user_id = $1 ORDER BY created_at ASC LIMIT 1000",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}

pub(crate) async fn list_owned(
    db: &mut PgConnection,
    user_id: Uuid,
    params: &ListQuery,
    offset: i64,
) -> Result<Vec<EntryListItem>, sqlx::Error> {
    let order = match params.sort_by {
        SortField::CreatedAt => "created_at",
        SortField::Title => "lower(title)",
        SortField::Rating => "rating",
    };
    let direction = match params.sort_order {
        SortOrder::Ascending => " ASC",
        SortOrder::Descending => " DESC",
    };
    let mut query = QueryBuilder::new(
        "SELECT id, title, type, status, rating, cover_image,
            NULLIF(genres::jsonb, 'null'::jsonb) AS genres, progress_unit, progress_total,
            current_progress, created_at FROM entries",
    );
    filter_owned(&mut query, user_id, params);
    query.push(" ORDER BY ").push(order).push(direction);
    if matches!(params.sort_by, SortField::Rating) {
        query.push(" NULLS LAST");
    }
    query
        .push(" LIMIT ")
        .push_bind(params.limit)
        .push(" OFFSET ")
        .push_bind(offset)
        .build_query_as()
        .fetch_all(db)
        .await
}

pub(crate) async fn count_owned(
    db: &mut PgConnection,
    user_id: Uuid,
    params: &ListQuery,
) -> Result<i64, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT count(id) FROM entries");
    filter_owned(&mut query, user_id, params);
    query.build_query_scalar().fetch_one(db).await
}

fn filter_owned(query: &mut QueryBuilder<'_, Postgres>, user_id: Uuid, params: &ListQuery) {
    query.push(" WHERE user_id = ").push_bind(user_id);
    if let Some(kind) = params.entry_type {
        query.push(" AND type = ").push_bind(kind);
    }
    if let Some(search) = &params.search {
        // El parámetro preserva el patrón ILIKE que ya acepta FastAPI.
        query
            .push(" AND title ILIKE ")
            .push_bind(format!("%{search}%"));
    }
}

pub(crate) async fn insert_entry(
    db: &mut PgConnection,
    user_id: Uuid,
    data: EntryCreate,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::new_v4();
    insert_entry_with_id(db, id, user_id, &data).await?;
    Ok(id)
}

pub(crate) async fn insert_entry_with_id(
    db: &mut PgConnection,
    id: Uuid,
    user_id: Uuid,
    data: &EntryCreate,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO entries
            (id, user_id, title, type, status, rating, year, notes, cover_image,
                progress_unit, progress_total, current_progress)
         VALUES ($1, $2, $3, $4, $5, $6::text::numeric, $7, $8, $9, $10, $11::text::numeric, 0)",
    )
    .bind(id)
    .bind(user_id)
    .bind(&data.title)
    .bind(data.entry_type)
    .bind(data.status)
    .bind(data.rating.map(float_to_numeric))
    .bind(data.year)
    .bind(data.notes.as_deref())
    .bind(data.cover_image.as_deref())
    .bind(data.progress_unit)
    .bind(data.progress_total.map(float_to_numeric))
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn import_titles(
    pool: &PgPool,
    user_id: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT title FROM entries WHERE user_id = $1")
        .bind(user_id)
        .fetch_all(pool)
        .await
}

pub(crate) async fn import_title_count(
    db: &mut PgConnection,
    user_id: Uuid,
    normalized_title: &str,
) -> Result<i64, sqlx::Error> {
    // Dos coincidencias bastan para reproducir scalar_one_or_none del repositorio Python.
    sqlx::query_scalar(
        "SELECT count(*) FROM (
            SELECT 1 FROM entries WHERE user_id = $1 AND lower(title) = $2 LIMIT 2
         ) AS matching",
    )
    .bind(user_id)
    .bind(normalized_title)
    .fetch_one(db)
    .await
}

pub(crate) async fn modify_entry(
    db: &mut PgConnection,
    entry: &Entry,
    update: EntryUpdate,
) -> Result<(), sqlx::Error> {
    let start = "UPDATE entries SET ";
    let mut query = QueryBuilder::new(start);
    push_change(
        &mut query,
        "title",
        "",
        changed(update.title, Some(&entry.title)),
    );
    push_change(
        &mut query,
        "type",
        "",
        update.entry_type.filter(|kind| *kind != entry.r#type),
    );
    push_change(
        &mut query,
        "status",
        "",
        update.status.filter(|status| *status != entry.status),
    );
    push_change(
        &mut query,
        "rating",
        "::text::numeric",
        changed_numeric(update.rating, entry.rating),
    );
    push_change(
        &mut query,
        "year",
        "",
        changed(update.year, entry.year.as_ref()),
    );
    push_change(
        &mut query,
        "notes",
        "",
        changed(update.notes, entry.notes.as_ref()),
    );
    push_change(
        &mut query,
        "cover_image",
        "",
        changed(update.cover_image, entry.cover_image.as_ref()),
    );
    push_change(
        &mut query,
        "genres",
        "",
        changed(update.genres, entry.genres.as_deref()).map(Json),
    );
    push_change(
        &mut query,
        "progress_unit",
        "",
        changed(update.progress_unit, entry.progress_unit.as_ref()),
    );
    push_change(
        &mut query,
        "progress_total",
        "::text::numeric",
        changed_numeric(update.progress_total, entry.progress_total),
    );
    push_change(
        &mut query,
        "current_progress",
        "::text::numeric",
        changed_numeric(update.current_progress, entry.current_progress),
    );
    if query.sql() != start {
        query
            .push("updated_at = now() WHERE id = ")
            .push_bind(entry.id)
            .push(" AND user_id = ")
            .push_bind(entry.user_id)
            .build()
            .execute(db)
            .await?;
    }
    Ok(())
}

fn changed<T: PartialEq>(proposed: Option<Option<T>>, current: Option<&T>) -> Option<Option<T>> {
    proposed.filter(|incoming| incoming.as_ref() != current)
}

fn changed_numeric(
    proposed: Option<Option<f64>>,
    current: Option<Decimal>,
) -> Option<Option<String>> {
    proposed
        .filter(|incoming| match (current, incoming) {
            (None, None) => false,
            (Some(current), Some(value)) => Decimal::from_f64_retain(*value) != Some(current),
            _ => true,
        })
        .map(|incoming| incoming.map(float_to_numeric))
}

fn float_to_numeric(value: f64) -> String {
    // Conserva los decimales del float antes de que PostgreSQL aplique la escala,
    // igual que asyncpg. Por ejemplo, 1.005 queda justo por debajo del punto medio.
    Decimal::from_f64_retain(value).map_or_else(|| value.to_string(), |number| number.to_string())
}

fn push_change<'args, T>(
    query: &mut QueryBuilder<'args, Postgres>,
    column: &'static str,
    cast: &'static str,
    value: Option<T>,
) where
    T: 'args + Encode<'args, Postgres> + Type<Postgres>,
{
    if let Some(value) = value {
        query
            .push(column)
            .push(" = ")
            .push_bind(value)
            .push(cast)
            .push(", ");
    }
}

pub(crate) async fn update_cover(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
    path: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE entries SET cover_image = $3, updated_at = now()
         WHERE id = $1 AND user_id = $2 AND cover_image IS DISTINCT FROM $3",
    )
    .bind(entry_id)
    .bind(user_id)
    .bind(path)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn delete_owned(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM entries WHERE id = $1 AND user_id = $2")
        .bind(entry_id)
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(result.rows_affected() != 0)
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

pub(crate) fn serialize_number<S: Serializer>(
    value: &Option<Decimal>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    // El dominio usa decimales y el contrato HTTP los entrega como números JSON.
    value.as_ref().map(Decimal::as_f64).serialize(serializer)
}

pub(crate) fn serialize_timestamp<S: Serializer>(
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
