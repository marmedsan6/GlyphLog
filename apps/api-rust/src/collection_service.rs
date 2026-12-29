//! Reglas de negocio de la colección, independientes del transporte HTTP.

use axum::body::Bytes;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    collection::{EntryCreate, EntryPage, EntryUpdate, ListQuery, PROGRESS_LIMIT, unit_label},
    cover::{self, PendingCover},
    entry_repository::{self, Entry, EntryType, ExternalSource},
    entry_service::{self, ProgressChange},
    error::ApiError,
    external_search::{ExternalSearchService, StoredCatalogFields},
    progress::{ProgressUnit, WHOLE_UNIT, status_after_progress},
};

const TYPE_CONFLICT: &str = "La entrada tiene historial de progreso. Para cambiar el tipo, confirma Reiniciar seguimiento (esto conservará el historial previo y pondrá el progreso actual a 0).";
const UNIT_CONFLICT: &str = "La entrada tiene historial de progreso. Para cambiar la unidad, confirma Reiniciar seguimiento (esto conservará el historial previo y pondrá el progreso actual a 0).";

pub(crate) async fn list_entries(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    query: Result<ListQuery, ApiError>,
) -> Result<EntryPage, ApiError> {
    let mut tx = pool.begin().await?;
    let user = auth::authenticate(&mut tx, jwt, token).await?;
    let query = query?;
    if query.page < 1 {
        return Err(ApiError::Invalid("page debe ser mayor o igual a 1".into()));
    }
    if !(1..=100).contains(&query.limit) {
        return Err(ApiError::Invalid("limit debe estar entre 1 y 100".into()));
    }
    let offset = (query.page - 1)
        .checked_mul(query.limit)
        .ok_or(ApiError::Internal)?;
    let entries = entry_repository::list_owned(&mut tx, user.id, &query, offset).await?;
    let status_counts = entry_repository::status_counts(&mut tx, user.id, &query).await?;
    let total = status_counts.total(query.status);
    tx.rollback().await?;
    Ok(EntryPage {
        entries,
        status_counts,
        total,
        page: query.page,
        limit: query.limit,
        total_pages: total / query.limit + i64::from(total % query.limit != 0),
    })
}

pub(crate) async fn create_entry(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<(EntryCreate, Option<Bytes>), ApiError>,
    catalog: Arc<ExternalSearchService>,
) -> Result<Entry, ApiError> {
    let mut tx = pool.begin().await?;
    let user = auth::authenticate(&mut tx, jwt, token).await?;
    let (mut data, cover) = request?;
    let cover = if let Some(content) = cover {
        let cover = PendingCover::save(content).await?;
        data.cover_image = Some(cover.url().to_owned());
        Some(cover)
    } else {
        None
    };
    let entry = create_owned(&mut tx, user.id, data).await?;
    tx.commit().await?;
    if let Some(cover) = cover {
        cover.keep();
    }
    let stored = StoredCatalogFields {
        season: entry.season.is_some(),
        external_ref: entry.external_id.is_some(),
    };
    let missing_season = entry.r#type == EntryType::Anime && !stored.season;
    if entry.genres.as_deref().is_none_or(Vec::is_empty) || missing_season || !stored.external_ref {
        let pool = pool.clone();
        let title = entry.title.clone();
        let (id, kind, user_id) = (entry.id, entry.r#type, user.id);
        // El alta ya está confirmada. La búsqueda no retiene una conexión del pool.
        tokio::spawn(async move {
            if let Some(update) = catalog.enrichment(&title, kind, false, stored).await {
                let result = async {
                    let mut db = pool.acquire().await?;
                    entry_repository::enrich_owned(&mut db, user_id, id, update).await
                }
                .await;
                if result.is_err() {
                    eprintln!("No se pudieron auto-poblar los géneros de la entrada");
                }
            }
        });
    }
    Ok(entry)
}

pub(crate) async fn create_owned(
    db: &mut sqlx::PgConnection,
    user: Uuid,
    data: EntryCreate,
) -> Result<Entry, ApiError> {
    let id = entry_repository::insert_entry(db, user, data)
        .await
        .map_err(|error| map_integrity(error, "Ya tienes esta entrada en tu colección"))?;
    entry_repository::find_owned(db, id, user)
        .await?
        .ok_or(ApiError::NotFound)
}

pub(crate) async fn update_entry(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    mut request: Result<(Uuid, EntryUpdate), ApiError>,
    catalog: &ExternalSearchService,
) -> Result<Entry, ApiError> {
    if let Ok((id, data)) = &mut request {
        data.release = entry_service::lookup_release(
            pool,
            jwt,
            token,
            catalog,
            *id,
            ProgressChange::Edit(data),
        )
        .await?;
    }
    let mut tx = pool.begin().await?;
    let user = auth::authenticate_assistant(&mut tx, jwt, token).await?;
    let (entry_id, data) = request?;
    let previous_cover = if data.cover_image.is_some() {
        entry_repository::lock_owned(&mut tx, entry_id, user.id)
            .await?
            .and_then(|entry| entry.cover_image)
    } else {
        None
    };
    let entry = update_owned(&mut tx, user.id, user.source, entry_id, data).await?;
    tx.commit().await?;
    cover::discard(pool, previous_cover).await;
    Ok(entry)
}

pub(crate) async fn update_owned(
    db: &mut sqlx::PgConnection,
    user_id: Uuid,
    source: &str,
    entry_id: Uuid,
    mut data: EntryUpdate,
) -> Result<Entry, ApiError> {
    entry_repository::lock_owned(db, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    // Una escritura de progreso que terminó mientras esperábamos el bloqueo puede
    // haber creado el primer evento. Lee el historial con un snapshot posterior.
    let mut entry = entry_repository::find_owned(db, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if data
        .expected_updated_at
        .is_some_and(|expected| entry.updated_at > expected)
    {
        return Err(ApiError::EntryModified);
    }
    let stored_source = entry
        .external_source
        .as_deref()
        .and_then(ExternalSource::parse);
    data.apply_type_rules(entry.r#type, stored_source)?;
    let kind = data.entry_type.unwrap_or(entry.r#type);
    let fixed_unit = kind.fixed_unit();
    let unit = data.progress_unit.flatten();

    if entry.has_history && kind != entry.r#type {
        return Err(ApiError::Conflict(TYPE_CONFLICT));
    }
    if let Some(unit) = unit.filter(|unit| *unit != fixed_unit) {
        if entry.has_history {
            return Err(ApiError::Conflict(UNIT_CONFLICT));
        }
        return Err(ApiError::Invalid(format!(
            "La unidad 'ProgressUnit.{}' no es válida para el tipo '{}'. Unidad fija: {}",
            unit_label(unit),
            kind.as_str(),
            unit_label(fixed_unit),
        )));
    }
    if kind != entry.r#type {
        data.progress_unit = Some(Some(fixed_unit));
    }
    let current = data.current_progress.unwrap_or(entry.current_progress);
    let total = data.progress_total.unwrap_or(entry.progress_total);
    if kind != EntryType::Game
        && matches!((current,total), (Some(value),Some(limit)) if value > limit)
    {
        return Err(ApiError::Invalid(PROGRESS_LIMIT.into()));
    }
    if current != entry.current_progress {
        let unit = data
            .progress_unit
            .flatten()
            .or(entry.progress_unit)
            .unwrap_or(fixed_unit);
        if unit != ProgressUnit::Hours && current.is_some_and(|value| !value.fract().is_zero()) {
            return Err(ApiError::Invalid(WHOLE_UNIT.into()));
        }
        entry_service::refresh_locked(db, &mut entry, data.release.as_ref(), current, total)
            .await?;
        data.status = Some(status_after_progress(
            &entry,
            kind,
            current,
            total,
            data.status,
            false,
        ));
        // Al quitar el seguimiento se conserva NULL en la entrada. El historial
        // numérico refleja que el progreso acumulado queda a cero.
        entry_repository::record_progress(
            db,
            &entry,
            unit,
            None,
            current.unwrap_or_default(),
            source,
        )
        .await?;
    }

    entry_repository::modify_entry(db, &entry, data)
        .await
        .map_err(|error| map_integrity(error, "Ya tienes una entrada con ese título y tipo"))?;
    entry_repository::find_owned(db, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)
}

pub(crate) async fn delete_entry(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    entry_id: Result<Uuid, ApiError>,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let user_id = auth::authenticate_assistant(&mut tx, jwt, token).await?.id;
    let cover = entry_repository::delete_owned(&mut tx, entry_id?, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    cover::discard(pool, cover).await;
    Ok(())
}

fn map_integrity(error: sqlx::Error, detail: &'static str) -> ApiError {
    if error
        .as_database_error()
        .is_some_and(|database| database.is_unique_violation())
    {
        ApiError::Conflict(detail)
    } else {
        error.into()
    }
}
