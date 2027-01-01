//! Caché de catálogo compartida (`works`) y lo que de ella pasa a las entradas.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgExecutor, PgPool, types::Json};
use uuid::Uuid;

use crate::{
    entry_repository::{EntryStatus, EntryType, ExternalSource, ReleaseStatus},
    work::{Airing, DetailSource, Work, WorkKind, aired_episodes},
};

pub(crate) struct StoredWork {
    pub(crate) work: Work,
    pub(crate) fetched_at: DateTime<Utc>,
}

pub(crate) async fn find(
    db: impl PgExecutor<'_>,
    source: DetailSource,
    kind: EntryType,
    external_id: &str,
) -> sqlx::Result<Option<StoredWork>> {
    let row: Option<(serde_json::Value, DateTime<Utc>)> =
        sqlx::query_as("SELECT data, fetched_at FROM works WHERE source = $1 AND external_id = $2")
            .bind(source.storage(kind))
            .bind(external_id)
            .fetch_optional(db)
            .await?;
    // Una fila que esta versión no entiende equivale a no tenerla: se vuelve a pedir.
    Ok(row.and_then(|(data, fetched_at)| {
        let work = serde_json::from_value(data).ok()?;
        Some(StoredWork { work, fetched_at })
    }))
}

/// Guarda lo descargado, salvo que otra consulta posterior haya terminado antes. Si la obra tiene más episodios que antes, crece el total de las
/// entradas que tenían el del catálogo; el que escribió cada persona no se toca, salvo en las
/// series (`sync_series`). `false` si no era lo último.
pub(crate) async fn save(
    db: &PgPool,
    source: DetailSource,
    kind: EntryType,
    external_id: &str,
    work: &Work,
    fetched_at: DateTime<Utc>,
) -> sqlx::Result<bool> {
    let mut tx = db.begin().await?;
    let previous: Option<Option<i64>> = sqlx::query_scalar(
        "SELECT (data->>'total')::bigint FROM works WHERE source = $1 AND external_id = $2 FOR UPDATE",
    )
    .bind(source.storage(kind))
    .bind(external_id)
    .fetch_optional(&mut *tx)
    .await?;
    let saved = sqlx::query(
        "INSERT INTO works (source, external_id, data, fetched_at) VALUES ($1, $2, $3, $4)
         ON CONFLICT (source, external_id) DO UPDATE SET data = $3, fetched_at = $4
         WHERE works.fetched_at <= $4",
    )
    .bind(source.storage(kind))
    .bind(external_id)
    .bind(Json(work))
    .bind(fetched_at)
    .execute(&mut *tx)
    .await?;
    if saved.rows_affected() == 0 {
        return Ok(false);
    }
    if source == DetailSource::Trakt && kind == EntryType::Series {
        sync_series(&mut tx, None, external_id, work).await?;
    } else if let (Some(previous), Some(total), Some(kind)) =
        (previous.flatten(), work.total.map(i64::from), work.kind)
        && total > previous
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
    tx.commit().await?;
    Ok(true)
}

/// Una serie que se añade ya completada parte de lo emitido. Sin esto no se sabría después si
/// una temporada es nueva. No es un avance: no pasa por el historial.
pub(crate) async fn complete_series(
    db: &mut PgConnection,
    entry_id: Uuid,
    work: &Work,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE entries SET current_progress = LEAST($2, progress_total)
         WHERE id = $1 AND type = 'series' AND status = 'completed'
         AND COALESCE(current_progress, 0) = 0",
    )
    .bind(entry_id)
    .bind(i64::from(aired_episodes(&work.seasons, Utc::now())))
    .execute(db)
    .await?;
    Ok(())
}

/// El total y el final de una serie los manda el catálogo: cambian al anunciarse o recortarse
/// una temporada, y una serie terminada puede volver. Sustituye al total escrito a mano, que
/// impediría marcar lo que falta, pero no baja de lo ya visto. El estado de la entrada no se
/// toca. Tampoco es actividad. Al vincular, solo esa entrada: con todas, dos personas que
/// vinculan la misma serie a la vez se bloquearían entre sí.
async fn sync_series(
    db: &mut PgConnection,
    entry_id: Option<Uuid>,
    external_id: &str,
    work: &Work,
) -> sqlx::Result<()> {
    let release = work.airing.map(|airing| match airing {
        Airing::Finished | Airing::Cancelled => ReleaseStatus::Finished,
        _ => ReleaseStatus::Ongoing,
    });
    sqlx::query(
        "UPDATE entries SET
            release_status = COALESCE($3, release_status),
            progress_total = CASE
                WHEN COALESCE(current_progress, 0) <= $2 THEN $2
                ELSE progress_total END
         WHERE external_source = 'trakt' AND external_id = $1 AND type = 'series'
            AND ($4::uuid IS NULL OR id = $4)",
    )
    .bind(external_id)
    .bind(work.total.map(i64::from))
    .bind(release)
    .bind(entry_id)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub(crate) struct OwnedWork {
    pub(crate) id: Uuid,
    pub(crate) title: String,
    pub(crate) year: Option<i32>,
    pub(crate) r#type: EntryType,
    pub(crate) status: EntryStatus,
    pub(crate) external_source: Option<String>,
    pub(crate) external_id: Option<String>,
}

pub(crate) async fn owned_works(db: &PgPool, user_id: Uuid) -> sqlx::Result<Vec<OwnedWork>> {
    sqlx::query_as(
        "SELECT id, title, year, type, status, external_source, external_id FROM entries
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
    .execute(&mut *db)
    .await?;
    if source == ExternalSource::Trakt && work.kind == Some(WorkKind::Series) {
        sync_series(db, Some(entry_id), external_id, work).await?;
    }
    Ok(())
}
