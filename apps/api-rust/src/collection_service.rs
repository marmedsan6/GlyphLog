//! Reglas de negocio de la colección, independientes del transporte HTTP.

use axum::body::Bytes;
use rust_decimal::Decimal;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    collection::{EntryCreate, EntryPage, EntryUpdate, ListQuery, PROGRESS_LIMIT, unit_label},
    cover::PendingCover,
    entry_repository::{self, Entry, EntryType, ExternalSource},
    error::ApiError,
    external_search::{ExternalSearchService, StoredCatalogFields},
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
    let total = entry_repository::count_owned(&mut tx, user.id, &query).await?;
    tx.rollback().await?;
    Ok(EntryPage {
        entries,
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
    request: Result<(Uuid, EntryUpdate), ApiError>,
) -> Result<Entry, ApiError> {
    let mut tx = pool.begin().await?;
    let user_id = auth::authenticate_assistant(&mut tx, jwt, token).await?.id;
    let (entry_id, data) = request?;
    let entry = update_owned(&mut tx, user_id, entry_id, data).await?;
    tx.commit().await?;
    Ok(entry)
}

pub(crate) async fn update_owned(
    db: &mut sqlx::PgConnection,
    user_id: Uuid,
    entry_id: Uuid,
    mut data: EntryUpdate,
) -> Result<Entry, ApiError> {
    entry_repository::lock_owned(db, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    // Una escritura de progreso que terminó mientras esperábamos el bloqueo puede
    // haber creado el primer evento. Lee el historial con un snapshot posterior.
    let entry = entry_repository::find_owned(db, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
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
    validate_progress(&data, &entry)?;

    entry_repository::modify_entry(db, &entry, data)
        .await
        .map_err(|error| map_integrity(error, "Ya tienes una entrada con ese título y tipo"))?;
    entry_repository::find_owned(db, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)
}

fn validate_progress(data: &EntryUpdate, entry: &Entry) -> Result<(), ApiError> {
    let current = data.current_progress.flatten();
    let total = data.progress_total.flatten();
    // FastAPI usa el valor persistido si uno de los valores nuevos es null.
    let exceeds_total = match (current, total) {
        (Some(current), Some(total)) => current > total,
        (Some(current), None) => entry.progress_total.is_some_and(|total| {
            Decimal::from_f64_retain(current).is_none_or(|current| current > total)
        }),
        (None, Some(total)) => entry.current_progress.is_some_and(|current| {
            Decimal::from_f64_retain(total).is_some_and(|total| current > total)
        }),
        (None, None) => false,
    };
    if exceeds_total {
        Err(ApiError::Invalid(PROGRESS_LIMIT.into()))
    } else {
        Ok(())
    }
}

pub(crate) async fn delete_entry(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    entry_id: Result<Uuid, ApiError>,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let user_id = auth::authenticate_assistant(&mut tx, jwt, token).await?.id;
    if !entry_repository::delete_owned(&mut tx, entry_id?, user_id).await? {
        return Err(ApiError::NotFound);
    }
    tx.commit().await?;
    Ok(())
}

fn map_integrity(error: sqlx::Error, detail: &'static str) -> ApiError {
    if error
        .as_database_error()
        .and_then(|database| database.code())
        .is_some_and(|code| code.starts_with("23"))
    {
        ApiError::Conflict(detail)
    } else {
        error.into()
    }
}
