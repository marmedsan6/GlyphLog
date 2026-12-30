//! Casos de uso de lectura y actualización transaccional del progreso.

use chrono::Utc;
use rust_decimal::Decimal;

use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    collection::EntryUpdate,
    details_service,
    entry_repository::{self, Entry, EntryType, ReleaseLookup, ReleaseStatus},
    error::ApiError,
    external_search::ExternalSearchService,
    progress::{ProgressUpdate, check_aired, progress_unit, status_after_progress},
    work::{DetailSource, Work},
};

pub(crate) async fn get_entry(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    entry_id: Result<Uuid, ApiError>,
) -> Result<Entry, ApiError> {
    let mut tx = pool.begin().await?;
    let user = auth::authenticate(&mut tx, jwt, token).await?;
    let entry = entry_repository::find_owned(&mut tx, entry_id?, user.id)
        .await?
        .ok_or(ApiError::NotFound)?;
    // La petición de lectura deja intactos last_used_at y expires_at, igual que FastAPI.
    tx.rollback().await?;
    Ok(entry)
}

pub(crate) enum ProgressChange<'a> {
    Edit(&'a EntryUpdate),
    Record(&'a ProgressUpdate),
}

/// Solo la lectura previa usa esta instantánea. No se retienen conexiones
/// durante la llamada HTTP y la escritura vuelve a leer la fila con bloqueo.
pub(crate) async fn lookup_release(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    catalog: &ExternalSearchService,
    entry_id: Uuid,
    change: ProgressChange<'_>,
) -> Result<Option<ReleaseLookup>, ApiError> {
    let current = match change {
        ProgressChange::Edit(data) => data.current_progress.flatten(),
        ProgressChange::Record(update) => update.decimal(),
    };
    let Some(value) = current else {
        return Ok(None);
    };
    let entry = {
        let mut db = pool.acquire().await?;
        let owner = auth::lookup_owner(
            &mut db,
            jwt,
            token,
            matches!(change, ProgressChange::Edit(_)),
        )
        .await?;
        entry_repository::find_owned(&mut db, entry_id, owner)
            .await?
            .ok_or(ApiError::NotFound)?
    };
    // El catálogo manda en las series: al avanzar se pone al día lo emitido, el total y si ha
    // terminado. `load` lo escribe en la entrada, así que no hay nada que pasar a la escritura.
    if entry.r#type == EntryType::Series {
        if entry.external_source.as_deref() == Some("trakt")
            && Some(value) > entry.current_progress
            && let Some(id) = &entry.external_id
        {
            details_service::load(
                pool,
                catalog,
                DetailSource::Trakt,
                EntryType::Series,
                id,
                Work::default(),
            )
            .await?;
        }
        return Ok(None);
    }
    let total = match change {
        ProgressChange::Edit(data) => {
            if data.entry_type.is_some_and(|kind| kind != entry.r#type) {
                return Ok(None);
            }
            data.progress_total.unwrap_or(entry.progress_total)
        }
        ProgressChange::Record(_) => entry.progress_total,
    };
    if total != Some(value)
        || entry.current_progress == Some(value)
        || entry.r#type == EntryType::Game
        || entry.release_status == Some(ReleaseStatus::Finished)
        || entry.external_source.as_deref() != Some("anilist")
    {
        return Ok(None);
    }
    let Some(id) = entry.external_id else {
        return Ok(None);
    };
    let kind = entry.r#type;
    let status = catalog.release(kind, &id).await;
    Ok(Some(ReleaseLookup { kind, id, status }))
}

pub(crate) async fn refresh_locked(
    db: &mut sqlx::PgConnection,
    entry: &mut Entry,
    lookup: Option<&ReleaseLookup>,
    value: Option<Decimal>,
    total: Option<Decimal>,
) -> Result<(), ApiError> {
    if let Some(release) = lookup
        && entry.r#type == release.kind
        && entry.external_id.as_ref() == Some(&release.id)
        && entry.external_source.as_deref() == Some("anilist")
        && entry.release_status != Some(ReleaseStatus::Finished)
        && value == total
        && value != entry.current_progress
    {
        entry_repository::save_release(db, entry, release).await?;
        entry.release_status = release.status.or(entry.release_status);
    }
    Ok(())
}

pub(crate) async fn update_progress(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<(Uuid, ProgressUpdate), ApiError>,
    catalog: &ExternalSearchService,
) -> Result<Entry, ApiError> {
    let release = match &request {
        Ok((id, update)) => {
            lookup_release(
                pool,
                jwt,
                token,
                catalog,
                *id,
                ProgressChange::Record(update),
            )
            .await?
        }
        Err(_) => None,
    };
    // El servicio posee la transacción y presta acceso mutable a los repositorios.
    // Así la renovación, el historial y la actualización se confirman juntos.
    // Lección de Aprende Rust en https://aprenderust.dev/referencias-y-prestamos
    let mut tx = pool.begin().await?;
    let user = auth::authenticate(&mut tx, jwt, token).await?;
    let (entry_id, update) = request?;
    let entry = record_owned(
        &mut tx,
        user.id,
        user.source,
        entry_id,
        &update,
        release.as_ref(),
    )
    .await?;
    tx.commit().await?;
    Ok(entry)
}

/// Registra un avance de progreso de una entrada del usuario dentro de la transacción
/// del llamador, incluidas las propuestas de GlyphAI.
pub(crate) async fn record_owned(
    tx: &mut sqlx::PgConnection,
    user_id: Uuid,
    source: &str,
    entry_id: Uuid,
    update: &ProgressUpdate,
    release: Option<&ReleaseLookup>,
) -> Result<Entry, ApiError> {
    let mut entry = entry_repository::lock_owned(&mut *tx, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let unit = progress_unit(entry.progress_unit).map_err(ApiError::Invalid)?;
    let total = entry.progress_total;
    let new_value = update
        .validate(unit, entry.r#type, total)
        .map_err(ApiError::Invalid)?;
    check_aired(&entry, entry.r#type, Some(new_value), Utc::now()).map_err(ApiError::Invalid)?;
    refresh_locked(tx, &mut entry, release, Some(new_value), total).await?;
    let new_status = status_after_progress(
        &entry,
        entry.r#type,
        Some(new_value),
        total,
        update.status,
        update.wants_completion(total),
    );
    if entry.r#type == EntryType::Movie
        && entry.current_progress == Some(new_value)
        && update.note.is_none()
    {
        // Repetir «vista» no es verla otra vez, pero sin verla se puede abandonar.
        if new_status == entry.status {
            return Ok(entry);
        }
        entry_repository::update_progress(&mut *tx, entry_id, user_id, new_value, new_status)
            .await?;
        return entry_repository::find_owned(&mut *tx, entry_id, user_id)
            .await?
            .ok_or(ApiError::NotFound);
    }

    entry_repository::record_progress(
        &mut *tx,
        &entry,
        unit,
        update.note.as_deref(),
        new_value,
        source,
    )
    .await?;
    // POST admite repetir el valor para añadir una nota al historial.
    if entry.current_progress != Some(new_value) || new_status != entry.status {
        entry_repository::update_progress(&mut *tx, entry_id, user_id, new_value, new_status)
            .await?;
        entry = entry_repository::find_owned(&mut *tx, entry_id, user_id)
            .await?
            .ok_or(ApiError::NotFound)?;
    }
    entry.has_history = true;
    Ok(entry)
}
