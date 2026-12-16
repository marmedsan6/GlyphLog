//! Casos de uso de lectura y actualización transaccional del progreso.

use std::cmp::Ordering;

use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    entry_repository::{self, Entry, EntryStatus},
    error::ApiError,
    progress::{ProgressUpdate, progress_unit},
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

pub(crate) async fn update_progress(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<(Uuid, ProgressUpdate), ApiError>,
) -> Result<Entry, ApiError> {
    // El servicio posee la transacción y presta acceso mutable a los repositorios.
    // Así la renovación, el historial y la actualización se confirman juntos.
    // Lección de Aprende Rust en https://aprenderust.dev/referencias-y-prestamos
    let mut tx = pool.begin().await?;
    let user = auth::authenticate(&mut tx, jwt, token).await?;
    let (entry_id, update) = request?;
    let entry = record_owned(&mut tx, user.id, user.source, entry_id, &update).await?;
    tx.commit().await?;
    Ok(entry)
}

/// Registra un avance de progreso de una entrada del usuario dentro de la transacción
/// del llamador: añade el evento al historial y completa la entrada si llega al total.
pub(crate) async fn record_owned(
    tx: &mut sqlx::PgConnection,
    user_id: Uuid,
    source: &str,
    entry_id: Uuid,
    update: &ProgressUpdate,
) -> Result<Entry, ApiError> {
    let mut entry = entry_repository::lock_owned(&mut *tx, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let unit = progress_unit(entry.progress_unit).map_err(ApiError::Invalid)?;
    let completes = update
        .completes(unit, entry.progress_total)
        .map_err(ApiError::Invalid)?;
    let new_value = update.decimal().ok_or(ApiError::Internal)?;
    let new_status = if completes {
        EntryStatus::Completed
    } else {
        entry.status
    };

    entry_repository::record_progress(&mut *tx, &entry, unit, update, new_value, source).await?;
    // La escritura repetida crea historial, pero FastAPI deja el timestamp si el ORM
    // considera iguales el valor y el estado. Compara los mismos tipos que el original.
    if entry
        .current_progress
        .is_none_or(|value| update.compare(value) != Ordering::Equal)
        || new_status != entry.status
    {
        entry_repository::update_progress(&mut *tx, entry_id, user_id, new_value, new_status)
            .await?;
        entry = entry_repository::find_owned(&mut *tx, entry_id, user_id)
            .await?
            .ok_or(ApiError::NotFound)?;
    }
    entry.has_history = true;
    Ok(entry)
}
