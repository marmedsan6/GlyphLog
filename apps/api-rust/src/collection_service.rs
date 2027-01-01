//! Reglas de negocio de la colección, independientes del transporte HTTP.

use axum::body::Bytes;
use chrono::Utc;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    catalog_queue::{self, Job, Origin},
    collection::{
        EntryCreate, EntryPage, EntryUpdate, ListQuery, MOVIE_STATUS, PROGRESS_LIMIT, unit_label,
    },
    cover::{self, PendingCover},
    details_service,
    entry_repository::{self, Entry, EntryStatus, EntryType, ExternalRef, ExternalSource},
    entry_service::{self, ProgressChange},
    error::ApiError,
    external_search::{ExternalSearchService, StoredCatalogFields},
    progress::{ProgressUnit, WHOLE_UNIT, check_aired, status_after_progress},
    rate_limit::{RateLimiter, Route},
    work::{DetailSource, Work},
    works_repository,
};

pub(crate) const DUPLICATE: &str = "Ya tienes una entrada con ese título y tipo";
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
        .ok_or_else(|| ApiError::Invalid("page está fuera de rango".into()))?;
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
    uploads: &RateLimiter,
    catalog_limit: &RateLimiter,
    token: &str,
    request: Result<(EntryCreate, Option<Bytes>), ApiError>,
    catalog: Arc<ExternalSearchService>,
) -> Result<Entry, ApiError> {
    // Trakt se consulta antes de abrir la transacción: no se retiene una conexión esperando.
    let work = match &request {
        Ok((data, _)) => screen_work(pool, jwt, token, &catalog, data).await?,
        Err(_) => None,
    };
    let (request, content) = match request {
        Ok((data, content)) => (Ok(data), content),
        Err(error) => (Err(error), None),
    };
    let cover = if let Some(content) = content {
        let user = {
            let mut db = pool.acquire().await?;
            auth::lookup_owner(&mut db, jwt, token, false).await?
        };
        uploads.check_user(Route::CoverUpload, user)?;
        Some(PendingCover::save(content).await?)
    } else {
        None
    };
    let mut tx = pool.begin().await?;
    let user = auth::authenticate(&mut tx, jwt, token).await?;
    let mut data = request?;
    if let Some(cover) = &cover {
        data.cover_image = Some(cover.url().to_owned());
    } else {
        cover::check_reference(&mut tx, user.id, data.cover_image.as_deref()).await?;
    }
    let mut entry = create_owned(&mut tx, user.id, user.source, data).await?;
    if let (Some(work), Some(id)) = (work, entry.external_id.clone()) {
        works_repository::link(&mut tx, entry.id, ExternalSource::Trakt, &id, &work).await?;
        works_repository::complete_series(&mut tx, entry.id, &work).await?;
        entry = entry_repository::find_owned(&mut tx, entry.id, user.id)
            .await?
            .ok_or(ApiError::NotFound)?;
    }
    tx.commit().await?;
    if let Some(cover) = cover {
        cover.keep();
    }
    let stored = StoredCatalogFields {
        season: entry.season.is_some(),
        external_ref: entry.external_id.is_some(),
        year: entry.year,
    };
    let missing_season = entry.r#type == EntryType::Anime && !stored.season;
    if entry.genres.as_deref().is_none_or(Vec::is_empty) || missing_season || !stored.external_ref {
        let pool = pool.clone();
        let user_id = user.id;
        let job = Job {
            id: entry.id,
            title: entry.title.clone(),
            kind: entry.r#type,
            stored,
            origin: Origin::Creation,
            anilist_id: None,
        };
        // El alta ya está confirmada y la búsqueda no retiene una conexión del pool. Pasado el
        // límite de la cuenta, espera su turno en la cola en vez de ir directa al catálogo.
        if catalog_limit.check_user(Route::Enrichment, user_id).is_ok() {
            tokio::spawn(async move {
                if let Some(update) = catalog
                    .enrichment(&job.title, job.kind, false, job.stored)
                    .await
                {
                    catalog_queue::apply(&pool, &catalog, user_id, &job, update).await;
                }
            });
        } else {
            catalog_queue::enqueue(pool, catalog, user_id, vec![job]);
        }
    }
    Ok(entry)
}

/// Obra de una serie o película que se añade desde el catálogo. `None` si no viene de él o si
/// Trakt no responde: la entrada se crea igual y la ficha la completa después.
async fn screen_work(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    catalog: &ExternalSearchService,
    data: &EntryCreate,
) -> Result<Option<Work>, ApiError> {
    let Some(external) = data
        .external_ref
        .as_ref()
        .filter(|external| external.source == ExternalSource::Trakt)
    else {
        return Ok(None);
    };
    {
        let mut db = pool.acquire().await?;
        auth::lookup_owner(&mut db, jwt, token, false).await?;
    }
    let row = details_service::load(
        pool,
        catalog,
        DetailSource::Trakt,
        data.entry_type,
        &external.id,
        Work::default(),
    )
    .await?;
    match row {
        Some(row) if row.work.url.is_none() => {
            Err(ApiError::Invalid("Trakt no tiene esa obra".into()))
        }
        row => Ok(row.map(|row| row.work)),
    }
}

pub(crate) async fn create_owned(
    db: &mut sqlx::PgConnection,
    user: Uuid,
    source: &str,
    mut data: EntryCreate,
) -> Result<Entry, ApiError> {
    const DUPLICATE: &str = "Ya tienes esta entrada en tu colección";
    if data.entry_type == EntryType::Movie {
        data.progress_total = Some(1.0);
    }
    if !data.entry_type.allows(data.status) {
        return Err(ApiError::Invalid(MOVIE_STATUS.into()));
    }
    if entry_repository::has_duplicate(
        db,
        user,
        None,
        data.entry_type,
        &data.title,
        data.year,
        data.external_ref.as_ref(),
    )
    .await?
    {
        return Err(ApiError::Conflict(DUPLICATE));
    }
    if !entry_repository::has_room(db, user).await? {
        return Err(ApiError::Invalid(entry_repository::collection_full()));
    }
    let seen = data.entry_type == EntryType::Movie && data.status == EntryStatus::Completed;
    // Dos altas a la vez pasan la comprobación; las para el índice único.
    let id = entry_repository::insert_entry(db, user, data)
        .await
        .map_err(|error| map_integrity(error, DUPLICATE))?;
    if seen {
        entry_repository::record_first_viewing(db, id, user, source).await?;
    }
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
    let new_cover = data.cover_image.as_ref().and_then(Option::as_deref);
    cover::check_reference(db, user_id, new_cover).await?;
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
    if kind == EntryType::Movie {
        data.apply_movie_rules(entry.status, entry.current_progress)?;
    }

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
    if kind == entry.r#type
        && data.external_ref.is_none()
        && let Some(catalog) = entry.catalog_total()
        && let Some(total) = data.progress_total
        && total != entry.progress_total
        && total != Some(catalog)
    {
        return Err(ApiError::Invalid(format!(
            "El total de esta serie lo pone Trakt: {catalog} episodios"
        )));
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
        check_aired(&entry, kind, current, Utc::now()).map_err(ApiError::Invalid)?;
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

    let title = data.title.as_deref().unwrap_or(&entry.title);
    let year = data.year.unwrap_or(entry.year);
    if (title, kind, year) != (entry.title.as_str(), entry.r#type, entry.year) {
        let external = match &data.external_ref {
            Some(external) => external.clone(),
            None => stored_source
                .zip(entry.external_id.clone())
                .map(|(source, id)| ExternalRef { source, id }),
        };
        if entry_repository::has_duplicate(
            db,
            user_id,
            Some(entry_id),
            kind,
            title,
            year,
            external.as_ref(),
        )
        .await?
        {
            return Err(ApiError::Conflict(DUPLICATE));
        }
    }
    entry_repository::modify_entry(db, &entry, data)
        .await
        .map_err(|error| map_integrity(error, DUPLICATE))?;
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

pub(crate) fn map_integrity(error: sqlx::Error, detail: &'static str) -> ApiError {
    if error
        .as_database_error()
        .is_some_and(|database| database.is_unique_violation())
    {
        ApiError::Conflict(detail)
    } else {
        error.into()
    }
}
