//! Caché de catálogo compartida (`works`) y lo que de ella pasa a las entradas.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool, types::Json};
use uuid::Uuid;

use crate::{
    entry_repository::{EntryStatus, EntryType, ExternalSource},
    work::{DetailSource, Work},
};

pub(crate) struct StoredWork {
    pub(crate) work: Work,
    pub(crate) fetched_at: DateTime<Utc>,
}

pub(crate) async fn find(
    db: &PgPool,
    source: DetailSource,
    external_id: &str,
) -> sqlx::Result<Option<StoredWork>> {
    let row: Option<(serde_json::Value, DateTime<Utc>)> =
        sqlx::query_as("SELECT data, fetched_at FROM works WHERE source = $1 AND external_id = $2")
            .bind(source.as_str())
            .bind(external_id)
            .fetch_optional(db)
            .await?;
    // Una fila que esta versión no entiende equivale a no tenerla: se vuelve a pedir.
    Ok(row.and_then(|(data, fetched_at)| {
        let work = serde_json::from_value(data).ok()?;
        Some(StoredWork { work, fetched_at })
    }))
}

/// Guarda lo descargado. Si la obra tiene más episodios que antes, crece el total de las
/// entradas que tenían el del catálogo; el que escribió cada persona no se toca.
pub(crate) async fn save(
    db: &PgPool,
    source: DetailSource,
    external_id: &str,
    work: &Work,
    fetched_at: DateTime<Utc>,
) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    let previous: Option<Option<i32>> = sqlx::query_scalar(
        "SELECT (data->>'total')::int FROM works WHERE source = $1 AND external_id = $2 FOR UPDATE",
    )
    .bind(source.as_str())
    .bind(external_id)
    .fetch_optional(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO works (source, external_id, data, fetched_at) VALUES ($1, $2, $3, $4)
         ON CONFLICT (source, external_id) DO UPDATE SET data = $3, fetched_at = $4",
    )
    .bind(source.as_str())
    .bind(external_id)
    .bind(Json(work))
    .bind(fetched_at)
    .execute(&mut *tx)
    .await?;
    if let (Some(previous), Some(total), Some(kind)) =
        (previous.flatten(), work.total.map(i64::from), work.kind)
        && total > i64::from(previous)
    {
        // No es actividad de la persona: `updated_at` se queda como estaba.
        sqlx::query(
            "UPDATE entries SET progress_total = $3
             WHERE external_source = $1 AND external_id = $2 AND progress_total = $4
             AND type = $5",
        )
        .bind(source.as_str())
        .bind(external_id)
        .bind(total)
        .bind(previous)
        .bind(EntryType::from(kind))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

#[derive(sqlx::FromRow)]
pub(crate) struct OwnedWork {
    pub(crate) id: Uuid,
    pub(crate) title: String,
    pub(crate) r#type: EntryType,
    pub(crate) status: EntryStatus,
    pub(crate) external_source: Option<String>,
    pub(crate) external_id: Option<String>,
}

pub(crate) async fn owned_works(db: &PgPool, user_id: Uuid) -> sqlx::Result<Vec<OwnedWork>> {
    sqlx::query_as(
        "SELECT id, title, type, status, external_source, external_id FROM entries
         WHERE user_id = $1 ORDER BY created_at",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}

/// Vincula la entrada y completa solo lo que estaba vacío. No cuenta como actividad: no
/// reordena la biblioteca ni invalida un cambio del seguimiento que esté en camino.
pub(crate) async fn link(
    db: &mut PgConnection,
    entry_id: Uuid,
    source: ExternalSource,
    external_id: &str,
    work: &Work,
) -> sqlx::Result<()> {
    let genres = (!work.genres.is_empty()).then_some(Json(&work.genres));
    sqlx::query(
        "UPDATE entries SET
            release_status = CASE WHEN external_id IS NOT DISTINCT FROM $3 THEN release_status END,
            external_source = $2, external_id = $3,
            cover_image = COALESCE(cover_image, $4),
            year = COALESCE(year, $5),
            season = CASE WHEN type = 'anime' THEN COALESCE(season, $6) END,
            genres = COALESCE(NULLIF(NULLIF(genres::jsonb, 'null'::jsonb), '[]'::jsonb), $7::jsonb)::json,
            progress_total = CASE
                WHEN type <> 'game' AND progress_total IS NULL
                    AND COALESCE(current_progress, 0) <= $8 THEN $8
                ELSE progress_total END
         WHERE id = $1",
    )
    .bind(entry_id)
    .bind(source.as_str())
    .bind(external_id)
    .bind(work.cover_image.as_deref().filter(|url| url.len() <= 500))
    .bind(work.year.filter(|year| (1950..=2100).contains(year)))
    .bind(work.season().map(|season| season.as_str()))
    .bind(genres)
    .bind(work.total.map(i64::from))
    .execute(db)
    .await?;
    Ok(())
}
