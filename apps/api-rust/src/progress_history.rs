//! Casos de uso para paginar eventos y reiniciar el seguimiento.

use chrono::{DateTime, SecondsFormat, Timelike, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    collection_service::DUPLICATE,
    entry_repository::{self, Entry, EntryType, ExternalRef, ExternalSource},
    error::ApiError,
    progress::{ProgressUnit, parse_nonnegative_float},
    progress_history_cursor::parse_cursor,
    progress_history_repository::{self, HistoryEvent},
};

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = PaginatedProgressHistoryResponse)]
pub(crate) struct HistoryPage {
    events: Vec<HistoryItem>,
    #[schema(required)]
    next_cursor: Option<String>,
    has_more: bool,
}

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = ProgressEventResponse)]
struct HistoryItem {
    #[serde(flatten)]
    event: HistoryEvent,
    #[schema(required)]
    delta: Option<f64>,
}

pub(crate) async fn get_history(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<(Uuid, i64), ApiError>,
    cursor: Option<&str>,
) -> Result<HistoryPage, ApiError> {
    let mut db = pool.acquire().await?;
    let user_id = auth::authenticate_jwt(&mut db, jwt, token).await?;
    let (entry_id, limit) = request?;
    entry_repository::find_owned(&mut db, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if !(1..=100).contains(&limit) {
        return Err(ApiError::Invalid("limit debe estar entre 1 y 100".into()));
    }
    let cursor = cursor
        .filter(|cursor| !cursor.is_empty())
        .map(|cursor| {
            parse_cursor(cursor).ok_or_else(|| {
                ApiError::Invalid(
                    "Formato de cursor inválido. Debe ser una cadena ISO-8601.".into(),
                )
            })
        })
        .transpose()?;

    // Se consulta un evento adicional para saber si hay otra página.
    let mut events =
        progress_history_repository::list(&mut db, entry_id, limit + 1, cursor).await?;
    let has_more = events.len() > limit as usize;
    if has_more {
        events.pop();
    }
    let next_cursor = events
        .last()
        .filter(|_| has_more)
        .map(|event| format_cursor(event.recorded_at));
    Ok(HistoryPage {
        events: events
            .into_iter()
            .map(|event| HistoryItem {
                delta: event
                    .previous_value
                    .map(|previous| event.current_value - previous),
                event,
            })
            .collect(),
        next_cursor,
        has_more,
    })
}

fn format_cursor(timestamp: DateTime<Utc>) -> String {
    let precision = if timestamp.nanosecond() == 0 {
        SecondsFormat::Secs
    } else {
        SecondsFormat::Micros
    };
    // next_cursor sigue datetime.isoformat() de FastAPI, que conserva +00:00.
    timestamp.to_rfc3339_opts(precision, false)
}

#[derive(utoipa::ToSchema, Debug)]
#[schema(as = ProgressResetRequest)]
pub(crate) struct ResetRequest {
    #[schema(max_length = 500)]
    reason: Option<String>,
    /// anime, manga, game, series o movie. Si se omite, es nulo o está vacío se conserva el tipo.
    #[schema(max_length = 20, pattern = "^(anime|manga|game|series|movie)?$")]
    new_type: Option<String>,
    #[schema(minimum = 0)]
    new_progress_total: Option<f64>,
}

impl ResetRequest {
    pub(crate) fn parse(value: Value) -> Result<Self, String> {
        let mut fields = match value {
            Value::Object(fields) => fields,
            Value::Null => return Err("Field required".into()),
            _ => {
                return Err(
                    "Input should be a valid dictionary or object to extract fields from".into(),
                );
            }
        };
        let reason = optional_text(fields.remove("reason"), 500);
        let new_type = optional_text(fields.remove("new_type"), 20);
        let new_progress_total = fields
            .get("new_progress_total")
            .filter(|value| !value.is_null())
            .map(|value| parse_nonnegative_float(value).map_err(str::to_owned))
            .transpose();
        match (reason, new_type, new_progress_total) {
            (Ok(reason), Ok(new_type), Ok(new_progress_total)) => Ok(Self {
                reason,
                new_type,
                new_progress_total,
            }),
            (reason, entry_type, total) => Err([reason.err(), entry_type.err(), total.err()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("; ")),
        }
    }
}

fn optional_text(value: Option<Value>, limit: usize) -> Result<Option<String>, String> {
    match value {
        Some(Value::String(text)) if text.chars().count() > limit => {
            Err(format!("String should have at most {limit} characters"))
        }
        Some(Value::String(text)) => Ok(Some(text)),
        Some(Value::Null) | None => Ok(None),
        _ => Err("Input should be a valid string".into()),
    }
}

pub(crate) async fn reset(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<(Uuid, ResetRequest), ApiError>,
) -> Result<Entry, ApiError> {
    let mut tx = pool.begin().await?;
    let user_id = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    let (entry_id, data) = request?;
    let mut entry = entry_repository::lock_owned(&mut tx, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    let entry_type = match data.new_type.as_deref().filter(|value| !value.is_empty()) {
        Some(raw) => EntryType::parse(raw)
            .ok_or_else(|| ApiError::Invalid(format!("Tipo de entrada inválido: '{raw}'")))?,
        None => entry.r#type,
    };
    let unit = entry_type.fixed_unit();
    let total = if entry_type == EntryType::Movie {
        Some(Decimal::ONE)
    } else if entry.r#type == EntryType::Movie && data.new_progress_total.is_none() {
        None
    } else if let Some(total) = entry.catalog_total().filter(|_| entry_type == entry.r#type) {
        Some(total)
    } else {
        reset_total(data.new_progress_total, entry.progress_total, unit)?
    };
    // Con otro tipo puede pasar a ser una obra que ya está en la biblioteca.
    if entry_type != entry.r#type {
        // El vínculo que conserva `reset_entry`: entre series y películas, ninguno.
        let external = entry
            .external_source
            .as_deref()
            .and_then(ExternalSource::parse)
            .filter(|source| {
                *source == ExternalSource::for_type(entry_type) && *source != ExternalSource::Trakt
            })
            .zip(entry.external_id.clone())
            .map(|(source, id)| ExternalRef { source, id });
        if entry_repository::has_duplicate(
            &mut tx,
            user_id,
            Some(entry_id),
            entry_type,
            &entry.title,
            entry.year,
            external.as_ref(),
        )
        .await?
        {
            return Err(ApiError::Conflict(DUPLICATE));
        }
    }
    let note = match data.reason.as_deref().filter(|value| !value.is_empty()) {
        Some(reason) => format!("Reinicio del seguimiento: {reason}"),
        None => "Reinicio del seguimiento".to_owned(),
    };
    progress_history_repository::record_reset(
        &mut tx,
        entry_id,
        user_id,
        entry.current_progress,
        unit,
        &note,
    )
    .await?;

    // Un reinicio repetido registra otro evento. Si los campos siguen iguales,
    // FastAPI no emite un UPDATE y PostgreSQL conserva updated_at.
    if entry.current_progress != Some(Decimal::ZERO)
        || entry.r#type != entry_type
        || entry.progress_unit != Some(unit)
        || entry.progress_total != total
    {
        progress_history_repository::reset_entry(
            &mut tx, entry_id, user_id, entry_type, unit, total,
        )
        .await?;
        entry = entry_repository::find_owned(&mut tx, entry_id, user_id)
            .await?
            .ok_or(ApiError::NotFound)?;
    }
    entry.has_history = true;
    tx.commit().await?;
    Ok(entry)
}

fn reset_total(
    requested: Option<f64>,
    stored: Option<Decimal>,
    unit: ProgressUnit,
) -> Result<Option<Decimal>, ApiError> {
    let Some(value) = requested.or_else(|| stored.map(|stored| stored.as_f64())) else {
        return Ok(None);
    };
    // EntryUpdate rechaza un total fraccionario para episodios y capítulos.
    // FastAPI lo valida dentro del servicio y responde con el error interno.
    if value < 0.0 || (unit != ProgressUnit::Hours && value.fract() != 0.0) {
        return Err(ApiError::Internal);
    }
    // asyncpg convierte el float al decimal exacto que PostgreSQL redondea según NUMERIC.
    Decimal::from_f64_retain(value)
        .map(Some)
        .ok_or(ApiError::Internal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reset_keeps_the_precision_postgres_needs_to_round() {
        let total = reset_total(Some(1.005), None, ProgressUnit::Hours)
            .unwrap()
            .unwrap();
        assert!(total < Decimal::new(1005, 3));
        assert!(matches!(
            reset_total(Some(1.005), None, ProgressUnit::Episodes),
            Err(ApiError::Internal)
        ));
    }

    #[test]
    fn reset_validation_reports_field_errors_in_schema_order() {
        assert_eq!(
            ResetRequest::parse(json!({
                "new_progress_total": -3, "new_type": "é".repeat(21), "reason": 0
            }))
            .unwrap_err(),
            "Input should be a valid string; String should have at most 20 characters; Input should be greater than or equal to 0"
        );
    }

    #[test]
    fn emitted_cursor_roundtrips_with_python_offset_and_precision() {
        let raw = "2024-07-14T03:04:05.001000+00:00";
        assert_eq!(format_cursor(parse_cursor(raw).unwrap()), raw);
    }
}
