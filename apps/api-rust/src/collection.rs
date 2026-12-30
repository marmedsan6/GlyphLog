//! Contrato de validación y paginación de las rutas de colección.

use std::{
    collections::{HashMap, HashSet},
    num::IntErrorKind,
};

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::Value;

use crate::{
    entry_repository::{
        EntryListItem, EntryStatus, EntryType, ExternalRef, ExternalSource, ReleaseLookup, Season,
    },
    error::ApiError,
    progress::ProgressUnit,
};

const ENTRY_TYPES: &str = "Input should be 'anime', 'manga', 'game', 'series' or 'movie'";
const ENTRY_STATUSES: &str =
    "Input should be 'watching', 'completed', 'on_hold', 'dropped' or 'plan_to_watch'";
const PROGRESS_UNITS: &str = "Input should be 'episodes', 'chapters', 'volumes', 'minutes', 'percentage', 'hours' or 'views'";
const SEASONS: &str = "Input should be 'winter', 'spring', 'summer' or 'fall'";
const SEASON_ONLY_ANIME: &str = "La temporada solo se puede indicar en anime";
const EXTERNAL_SOURCES: &str = "Input should be 'anilist', 'igdb' or 'trakt'";
const EXTERNAL_ID_MAX_LENGTH: usize = 32;
pub(crate) const MOVIE_STATUS: &str = "Una película solo puede estar pendiente, vista o abandonada";
pub(crate) const PROGRESS_LIMIT: &str =
    "El progreso actual no puede ser mayor que el total de progreso";

#[derive(utoipa::ToSchema, Clone, Copy)]
#[schema(rename_all = "snake_case")]
pub(crate) enum SortField {
    CreatedAt,
    UpdatedAt,
    Title,
    Rating,
}

#[derive(utoipa::ToSchema, Clone, Copy)]
pub(crate) enum SortOrder {
    #[schema(rename = "asc")]
    Ascending,
    #[schema(rename = "desc")]
    Descending,
}

#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ListQuery {
    #[param(rename = "type", nullable = false)]
    pub(crate) entry_type: Option<EntryType>,
    #[param(nullable = false)]
    pub(crate) search: Option<String>,
    #[param(nullable = false)]
    pub(crate) status: Option<EntryStatus>,
    #[param(required = false, default = "created_at")]
    pub(crate) sort_by: SortField,
    #[param(required = false, default = "desc")]
    pub(crate) sort_order: SortOrder,
    #[param(required = false, default = 1, minimum = 1)]
    pub(crate) page: i64,
    #[param(required = false, default = 15, minimum = 1, maximum = 100)]
    pub(crate) limit: i64,
}

impl ListQuery {
    pub(crate) fn parse(params: &HashMap<String, String>) -> Result<Self, ApiError> {
        let mut errors = Validation::default();
        let entry_type = errors
            .field(
                params
                    .get("type")
                    .map(|value| EntryType::parse(value).ok_or_else(|| ENTRY_TYPES.to_owned()))
                    .transpose(),
            )
            .flatten();
        let status = errors
            .field(
                params
                    .get("status")
                    .map(|value| EntryStatus::parse(value).ok_or_else(|| ENTRY_STATUSES.to_owned()))
                    .transpose(),
            )
            .flatten();
        let search = params
            .get("search")
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let sort_by = errors.field(match params.get("sort_by").map(String::as_str) {
            None | Some("created_at") => Ok(SortField::CreatedAt),
            Some("updated_at") => Ok(SortField::UpdatedAt),
            Some("title") => Ok(SortField::Title),
            Some("rating") => Ok(SortField::Rating),
            Some(_) => {
                Err("Input should be 'created_at', 'updated_at', 'title' or 'rating'".into())
            }
        });
        let sort_order = errors.field(match params.get("sort_order").map(String::as_str) {
            None | Some("desc") => Ok(SortOrder::Descending),
            Some("asc") => Ok(SortOrder::Ascending),
            Some(_) => Err("Input should be 'asc' or 'desc'".into()),
        });
        let page = errors.field(query_integer(params, "page", 1));
        let limit = errors.field(query_integer(params, "limit", 15));
        errors.finish()?;
        Ok(Self {
            entry_type,
            status,
            search,
            sort_by: sort_by.ok_or(ApiError::Internal)?,
            sort_order: sort_order.ok_or(ApiError::Internal)?,
            page: page.ok_or(ApiError::Internal)?,
            limit: limit.ok_or(ApiError::Internal)?,
        })
    }
}

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = PaginatedEntryResponse)]
pub(crate) struct EntryPage {
    pub(crate) entries: Vec<EntryListItem>,
    pub(crate) status_counts: StatusCounts,
    pub(crate) total: i64,
    pub(crate) page: i64,
    pub(crate) limit: i64,
    pub(crate) total_pages: i64,
}

#[derive(utoipa::ToSchema, Serialize, sqlx::FromRow)]
pub(crate) struct StatusCounts {
    watching: i64,
    completed: i64,
    on_hold: i64,
    dropped: i64,
    plan_to_watch: i64,
}

impl StatusCounts {
    pub(crate) fn total(&self, status: Option<EntryStatus>) -> i64 {
        match status {
            Some(EntryStatus::Watching) => self.watching,
            Some(EntryStatus::Completed) => self.completed,
            Some(EntryStatus::OnHold) => self.on_hold,
            Some(EntryStatus::Dropped) => self.dropped,
            Some(EntryStatus::PlanToWatch) => self.plan_to_watch,
            None => {
                self.watching + self.completed + self.on_hold + self.dropped + self.plan_to_watch
            }
        }
    }
}

pub(crate) struct EntryCreate {
    pub(crate) title: String,
    pub(crate) entry_type: EntryType,
    pub(crate) status: EntryStatus,
    pub(crate) rating: Option<f64>,
    pub(crate) year: Option<i32>,
    pub(crate) notes: Option<String>,
    pub(crate) cover_image: Option<String>,
    pub(crate) progress_unit: ProgressUnit,
    pub(crate) progress_total: Option<f64>,
    /// Solo lo trae la importación: el alta normal empieza en cero.
    pub(crate) current_progress: Option<f64>,
    pub(crate) season: Option<Season>,
    pub(crate) external_ref: Option<ExternalRef>,
}

impl EntryCreate {
    pub(crate) fn parse(mut fields: HashMap<String, String>) -> Result<Self, ApiError> {
        let required = ["type", "status"]
            .into_iter()
            .filter(|name| fields.get(*name).is_none_or(String::is_empty))
            .count();
        if required != 0 {
            return Err(ApiError::Invalid(
                vec!["Field required"; required].join("; "),
            ));
        }
        let rating = take_form(&mut fields, "rating")
            .map(form_float)
            .transpose()?;
        let year = take_form(&mut fields, "year").map(form_year).transpose()?;
        let notes = take_form(&mut fields, "notes");
        let cover_image = take_form(&mut fields, "cover_image_url");
        let progress_total = take_form(&mut fields, "progress_total")
            .map(form_float)
            .transpose()?;
        let explicit_unit = take_form(&mut fields, "progress_unit")
            .map(|value| enum_form("ProgressUnit", &value, parse_unit))
            .transpose()?;
        let season = take_form(&mut fields, "season");
        let external_source = take_form(&mut fields, "external_source");
        let external_id = take_form(&mut fields, "external_id");
        let entry_type = enum_form(
            "EntryType",
            &fields.remove("type").unwrap_or_default(),
            EntryType::parse,
        )?;
        let status = enum_form(
            "EntryStatus",
            &fields.remove("status").unwrap_or_default(),
            EntryStatus::parse,
        )?;

        let mut errors = Validation::default();
        let title = errors.field(parse_title(fields.remove("title").unwrap_or_default()));
        errors.field(rating.map(validate_rating).transpose());
        let year = errors.field(year.map(validate_year).transpose()).flatten();
        let notes = errors.field(notes.map(parse_notes).transpose()).flatten();
        let cover_image = errors
            .field(cover_image.map(parse_cover).transpose())
            .flatten();
        let progress_total = errors
            .field(progress_total.map(nonnegative).transpose())
            .flatten();
        let season = errors
            .field(season.map(|value| parse_season(&value)).transpose())
            .flatten();
        let external_source = errors
            .field(
                external_source
                    .map(|value| parse_external_source(&value))
                    .transpose(),
            )
            .flatten();
        let external_id = errors
            .field(external_id.map(parse_external_id).transpose())
            .flatten();
        errors.finish()?;
        if let Some(unit) = explicit_unit {
            validate_unit(entry_type, unit).map_err(model_error)?;
            validate_integer_total(progress_total, unit).map_err(model_error)?;
        }
        if season.is_some() && entry_type != EntryType::Anime {
            return Err(model_error(SEASON_ONLY_ANIME.into()));
        }
        let external_ref = match (external_source, external_id) {
            (None, None) => None,
            (Some(source), Some(id)) if source == ExternalSource::for_type(entry_type) => {
                Some(ExternalRef { source, id })
            }
            (Some(_), Some(_)) => {
                return Err(model_error("El origen no corresponde al tipo".into()));
            }
            _ => {
                return Err(model_error(
                    "external_source y external_id van juntos".into(),
                ));
            }
        };

        Ok(Self {
            title: title.ok_or(ApiError::Internal)?,
            entry_type,
            status,
            rating,
            year,
            notes,
            cover_image,
            progress_unit: entry_type.fixed_unit(),
            progress_total,
            current_progress: None,
            season,
            external_ref,
        })
    }
}

/// Los números también admiten texto numérico. La temporada solo se aplica al anime.
/// El total de episodios o capítulos debe ser entero y no puede ser menor que el progreso.
#[derive(utoipa::ToSchema)]
pub(crate) struct EntryUpdate {
    // El Option exterior representa un campo omitido. El interior distingue JSON null.
    #[schema(nullable = false, min_length = 1, max_length = 500, pattern = r"\S")]
    pub(crate) title: Option<String>,
    #[schema(rename = "type", nullable = false)]
    pub(crate) entry_type: Option<EntryType>,
    #[schema(nullable = false)]
    pub(crate) status: Option<EntryStatus>,
    #[schema(minimum = 1, maximum = 10)]
    pub(crate) rating: Option<Option<f64>>,
    #[schema(minimum = 1950, maximum = 2100)]
    pub(crate) year: Option<Option<i32>>,
    #[schema(max_length = 5000)]
    pub(crate) notes: Option<Option<String>>,
    #[schema(max_length = 500)]
    pub(crate) cover_image: Option<Option<String>>,
    pub(crate) genres: Option<Option<Vec<String>>>,
    pub(crate) progress_unit: Option<Option<ProgressUnit>>,
    #[schema(minimum = 0)]
    pub(crate) progress_total: Option<Option<Decimal>>,
    #[schema(minimum = 0)]
    pub(crate) current_progress: Option<Option<Decimal>>,
    /// Marca temporal RFC 3339 devuelta por la API. Conservar los microsegundos.
    pub(crate) expected_updated_at: Option<DateTime<Utc>>,
    #[schema(ignore)]
    pub(crate) release: Option<ReleaseLookup>,
    pub(crate) season: Option<Option<Season>>,
    // El PUT no acepta el id externo: solo lo fijan el enriquecimiento y las reglas de tipo.
    #[schema(ignore)]
    pub(crate) external_ref: Option<Option<ExternalRef>>,
}

impl EntryUpdate {
    pub(crate) fn parse(body: Value) -> Result<Self, ApiError> {
        let mut fields = match body {
            Value::Object(fields) => fields,
            Value::Null => return Err(ApiError::Invalid("Field required".into())),
            _ => {
                return Err(ApiError::Invalid(
                    "Input should be a valid dictionary or instance of EntryUpdate".into(),
                ));
            }
        };
        for key in ["type", "status"] {
            if fields.get(key).is_some_and(Value::is_null) {
                return Err(model_error(format!("{key} no puede ser nulo")));
            }
        }

        let mut errors = Validation::default();
        let result = Self {
            title: errors
                .field(
                    fields
                        .remove("title")
                        .map(|value| {
                            parse_title(if value.is_null() {
                                String::new()
                            } else {
                                string(value)?
                            })
                        })
                        .transpose(),
                )
                .flatten(),
            entry_type: errors
                .optional(fields.remove("type"), |value| {
                    enum_value(value, EntryType::parse, ENTRY_TYPES)
                })
                .flatten(),
            status: errors
                .optional(fields.remove("status"), |value| {
                    enum_value(value, EntryStatus::parse, ENTRY_STATUSES)
                })
                .flatten(),
            rating: errors.optional(fields.remove("rating"), |value| {
                validate_rating(number(value)?)
            }),
            year: errors.optional(fields.remove("year"), |value| {
                validate_year(integer(value)?)
            }),
            notes: errors.optional(fields.remove("notes"), |value| parse_notes(string(value)?)),
            cover_image: errors.optional(fields.remove("cover_image"), |value| {
                parse_cover(string(value)?)
            }),
            genres: errors
                .optional(fields.remove("genres"), parse_genres)
                .map(Option::flatten),
            progress_unit: errors.optional(fields.remove("progress_unit"), |value| {
                enum_value(value, parse_unit, PROGRESS_UNITS)
            }),
            progress_total: errors.optional(fields.remove("progress_total"), progress_decimal),
            current_progress: errors.optional(fields.remove("current_progress"), progress_decimal),
            expected_updated_at: errors
                .optional(fields.remove("expected_updated_at"), |value| {
                    DateTime::parse_from_rfc3339(&string(value)?)
                        .map(|date| date.with_timezone(&Utc))
                        .map_err(|_| "expected_updated_at debe ser una fecha RFC 3339".into())
                })
                .flatten(),
            release: None,
            season: errors.optional(fields.remove("season"), |value| {
                enum_value(value, Season::parse, SEASONS)
            }),
            external_ref: None,
        };
        errors.finish()?;

        if let (Some(kind), Some(Some(unit))) = (result.entry_type, result.progress_unit) {
            validate_unit(kind, unit).map_err(model_error)?;
        }
        let total = result.progress_total.flatten();
        if let Some(unit) = result.progress_unit.flatten() {
            validate_integer_total(total.map(|value| value.as_f64()), unit).map_err(model_error)?;
        }
        Ok(result)
    }
}

impl EntryUpdate {
    /// Ajusta la temporada y el id externo al tipo final de la entrada: el del cuerpo
    /// si viene, si no el guardado.
    pub(crate) fn apply_type_rules(
        &mut self,
        stored_type: EntryType,
        stored_source: Option<ExternalSource>,
    ) -> Result<(), ApiError> {
        let kind = self.entry_type.unwrap_or(stored_type);
        if kind != EntryType::Anime {
            if matches!(self.season, Some(Some(_))) {
                return Err(model_error(SEASON_ONLY_ANIME.into()));
            }
            self.season = Some(None);
        }
        // Trakt numera series y películas por separado: el mismo id es otra obra.
        let renumbered = kind != stored_type && stored_source == Some(ExternalSource::Trakt);
        if renumbered
            || stored_source.is_some_and(|source| source != ExternalSource::for_type(kind))
        {
            self.external_ref = Some(None);
        }
        Ok(())
    }

    /// Una película está pendiente, vista o abandonada, y su progreso es 0 o 1. Quien cambia
    /// el estado cambia también el progreso, y al revés; si llegan los dos, manda el estado.
    pub(crate) fn apply_movie_rules(
        &mut self,
        stored: EntryStatus,
        stored_progress: Option<Decimal>,
    ) -> Result<(), ApiError> {
        let requested = self.current_progress.flatten();
        let status = match (self.status, requested) {
            (Some(status), _) => status,
            (None, Some(value)) if !value.is_zero() => EntryStatus::Completed,
            (None, Some(_)) if stored == EntryStatus::Completed => EntryStatus::PlanToWatch,
            _ => stored,
        };
        if !EntryType::Movie.allows(status) {
            return Err(ApiError::Invalid(MOVIE_STATUS.into()));
        }
        self.status = Some(status);
        self.progress_total = Some(Some(Decimal::ONE));
        let seen = status == EntryStatus::Completed;
        let was_seen = stored_progress == Some(Decimal::ONE);
        self.current_progress = (seen != was_seen).then(|| Some(Decimal::from(u8::from(seen))));
        Ok(())
    }

    /// Descarta lo que el catálogo no debe tocar: nunca sobrescribe una temporada o un
    /// id externo ya guardados, ni pone temporada o un origen que no corresponden al tipo.
    pub(crate) fn keep_unknown_catalog_fields(
        &mut self,
        kind: EntryType,
        has_season: bool,
        has_external_ref: bool,
    ) {
        if has_season || kind != EntryType::Anime {
            self.season = None;
        }
        let mismatched = matches!(
            &self.external_ref,
            Some(Some(external)) if external.source != ExternalSource::for_type(kind)
        );
        if has_external_ref || mismatched {
            self.external_ref = None;
        }
    }
}

fn parse_season(value: &str) -> Result<Season, String> {
    Season::parse(value).ok_or_else(|| SEASONS.to_owned())
}

fn parse_external_source(value: &str) -> Result<ExternalSource, String> {
    ExternalSource::parse(value).ok_or_else(|| EXTERNAL_SOURCES.to_owned())
}

pub(crate) fn parse_external_id(value: String) -> Result<String, String> {
    if value.len() <= EXTERNAL_ID_MAX_LENGTH && value.bytes().all(|byte| byte.is_ascii_digit()) {
        // «01388» es la obra 1388: sin los ceros no se cuela dos veces.
        let canonical = value.trim_start_matches('0');
        Ok(match canonical {
            "" if !value.is_empty() => "0".into(),
            _ => canonical.into(),
        })
    } else {
        Err("Value error, external_id no es válido".into())
    }
}

fn validate_unit(kind: EntryType, unit: ProgressUnit) -> Result<(), String> {
    let fixed = kind.fixed_unit();
    if unit == fixed {
        Ok(())
    } else {
        Err(format!(
            "La unidad '{}' no es válida para el tipo '{}'. Unidad fija: {}",
            unit_label(unit),
            kind.as_str(),
            unit_label(fixed),
        ))
    }
}

#[derive(Default)]
struct Validation(Vec<String>);

impl Validation {
    fn field<T>(&mut self, value: Result<T, String>) -> Option<T> {
        match value {
            Ok(valid) => Some(valid),
            Err(error) => {
                self.0.push(error);
                None
            }
        }
    }

    fn optional<T>(
        &mut self,
        value: Option<Value>,
        parse: impl FnOnce(Value) -> Result<T, String>,
    ) -> Option<Option<T>> {
        match value {
            None => None,
            Some(Value::Null) => Some(None),
            Some(value) => self.field(parse(value)).map(Some),
        }
    }

    fn finish(self) -> Result<(), ApiError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(ApiError::Invalid(self.0.join("; ")))
        }
    }
}

fn model_error(reason: String) -> ApiError {
    ApiError::Invalid(format!("Value error, {reason}"))
}

pub(crate) fn query_integer(
    params: &HashMap<String, String>,
    key: &str,
    default: i64,
) -> Result<i64, String> {
    params
        .get(key)
        .map(|value| string_integer(value))
        .transpose()
        .map(|value| value.unwrap_or(default))
}

fn strip_digit_separators(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.iter().enumerate().any(|(index, ch)| {
        *ch == b'_'
            && !(index > 0
                && bytes[index - 1].is_ascii_digit()
                && bytes.get(index + 1).is_some_and(u8::is_ascii_digit))
    }) {
        return None;
    }
    Some(text.replace('_', ""))
}

fn string_integer(text: &str) -> Result<i64, String> {
    let error =
        || "Input should be a valid integer, unable to parse string as an integer".to_owned();
    let clean = strip_digit_separators(text.trim()).ok_or_else(error)?;
    let raw = match clean.split_once('.') {
        Some((integer, fraction))
            if !fraction.is_empty() && fraction.bytes().all(|byte| byte == b'0') =>
        {
            integer
        }
        Some(_) => return Err(error()),
        None => clean.as_str(),
    };
    raw.parse::<i64>()
        .or_else(|error| match error.kind() {
            IntErrorKind::PosOverflow => Ok(i64::MAX),
            IntErrorKind::NegOverflow => Ok(i64::MIN),
            _ => Err(error),
        })
        .map_err(|_| error())
}

fn take_form(fields: &mut HashMap<String, String>, key: &str) -> Option<String> {
    fields.remove(key).filter(|text| !text.is_empty())
}

fn form_float(text: String) -> Result<f64, ApiError> {
    strip_digit_separators(text.trim())
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| {
            ApiError::Invalid(format!(
                "could not convert string to float: {}",
                repr(&text)
            ))
        })
}

fn form_year(text: String) -> Result<i64, ApiError> {
    let error = || {
        ApiError::Invalid(format!(
            "invalid literal for int() with base 10: {}",
            repr(&text)
        ))
    };
    let clean = strip_digit_separators(text.trim()).ok_or_else(error)?;
    if clean.contains('.') {
        return Err(error());
    }
    string_integer(&clean).map_err(|_| error())
}

pub(crate) fn repr(value: &str) -> String {
    let quote = if value.contains('\'') && !value.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut repr = String::new();
    repr.push(quote);
    for ch in value.chars() {
        match ch {
            '\\' => repr.push_str("\\\\"),
            '\n' => repr.push_str("\\n"),
            '\r' => repr.push_str("\\r"),
            '\t' => repr.push_str("\\t"),
            ch if ch == quote => {
                repr.push('\\');
                repr.push(ch);
            }
            ch => repr.push(ch),
        }
    }
    repr.push(quote);
    repr
}

fn enum_form<T>(
    name: &str,
    value: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<T, ApiError> {
    parse(value).ok_or_else(|| ApiError::Invalid(format!("{} is not a valid {name}", repr(value))))
}

fn enum_value<T>(
    value: Value,
    parse: impl FnOnce(&str) -> Option<T>,
    error: &str,
) -> Result<T, String> {
    value
        .as_str()
        .and_then(parse)
        .ok_or_else(|| error.to_owned())
}

fn number(value: Value) -> Result<f64, String> {
    match value {
        Value::Number(number) => number
            .as_f64()
            .ok_or_else(|| "Input should be a valid number".into()),
        Value::Bool(flag) => Ok(f64::from(u8::from(flag))),
        Value::String(number) => strip_digit_separators(number.trim())
            .and_then(|text| text.parse().ok())
            .ok_or_else(|| {
                "Input should be a valid number, unable to parse string as a number".into()
            }),
        _ => Err("Input should be a valid number".into()),
    }
}

fn integer(value: Value) -> Result<i64, String> {
    match value {
        Value::Bool(flag) => Ok(i64::from(flag)),
        Value::String(text) => string_integer(&text),
        Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                return Ok(int);
            }
            if number.is_u64() {
                return Ok(i64::MAX);
            }
            let float = number.as_f64().ok_or("Input should be a finite number")?;
            if !float.is_finite() {
                Err("Input should be a finite number".into())
            } else if float.fract() != 0.0 {
                Err("Input should be a valid integer, got a number with a fractional part".into())
            } else {
                Ok(float as i64)
            }
        }
        _ => Err("Input should be a valid integer".into()),
    }
}

fn validate_rating(value: f64) -> Result<f64, String> {
    if value.is_nan() || value > 10.0 {
        Err("Input should be less than or equal to 10".into())
    } else if value < 1.0 {
        Err("Input should be greater than or equal to 1".into())
    } else {
        Ok(value)
    }
}

fn validate_year(year: i64) -> Result<i32, String> {
    if year < 1950 {
        Err("Input should be greater than or equal to 1950".into())
    } else if year > 2100 {
        Err("Input should be less than or equal to 2100".into())
    } else {
        Ok(year as i32)
    }
}

fn nonnegative(value: f64) -> Result<f64, String> {
    if value.is_nan() || value < 0.0 {
        Err("Input should be greater than or equal to 0".into())
    } else {
        Ok(value)
    }
}

fn string(value: Value) -> Result<String, String> {
    match value {
        Value::String(text) => Ok(text),
        _ => Err("Input should be a valid string".into()),
    }
}

// Comparamos y registramos el mismo valor que persiste NUMERIC(10,2).
fn progress_decimal(value: Value) -> Result<Decimal, String> {
    let value = nonnegative(number(value)?)?;
    Decimal::from_f64_retain(value)
        .map(|value| {
            value.round_dp_with_strategy(2, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
        })
        .filter(|value| *value < Decimal::from(100_000_000))
        .ok_or_else(|| "El progreso supera el máximo permitido".into())
}

fn parse_title(title: String) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        Err("Value error, El título no puede estar vacío".into())
    } else if title.chars().count() > 500 {
        Err("Value error, El título no puede superar los 500 caracteres".into())
    } else {
        Ok(title.to_owned())
    }
}

fn parse_notes(notes: String) -> Result<String, String> {
    if notes.chars().count() > 5000 {
        Err("String should have at most 5000 characters".into())
    } else {
        Ok(notes.trim().to_owned())
    }
}

/// Lo que escriben los catálogos, Simkl y la subida de archivos: direcciones `http(s)`, la
/// ruta de subidas y las imágenes de Trakt que sirve la propia API.
fn is_cover_address(cover: &str) -> bool {
    [
        "https://",
        "http://",
        "/uploads/covers/",
        "/api/v1/external/images/",
    ]
    .iter()
    .any(|prefix| cover.starts_with(prefix))
        && !cover
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '"' | '<' | '>'))
}

fn parse_cover(cover: String) -> Result<String, String> {
    if cover.chars().count() > 500 {
        Err("String should have at most 500 characters".into())
    } else if !cover.is_empty() && !is_cover_address(&cover) {
        Err("La portada tiene que ser una dirección http(s) o una imagen subida".into())
    } else {
        Ok(cover)
    }
}

const MAX_GENRES: usize = 30;
const MAX_GENRE_CHARS: usize = 50;

fn parse_genres(genres: Value) -> Result<Option<Vec<String>>, String> {
    let Value::Array(values) = genres else {
        return Err("Input should be a valid list".into());
    };
    let mut errors = Validation::default();
    let mut seen = HashSet::new();
    let cleaned: Vec<_> = values
        .into_iter()
        .filter_map(|value| {
            let genre = errors.field(string(value))?;
            let genre = genre.trim();
            (!genre.is_empty() && seen.insert(genre.to_lowercase())).then(|| genre.to_owned())
        })
        .collect();
    // Holgado: los catálogos dan menos de 15 géneros, de menos de 40 caracteres.
    if cleaned.len() > MAX_GENRES {
        errors
            .0
            .push(format!("Como mucho se admiten {MAX_GENRES} géneros"));
    } else if cleaned
        .iter()
        .any(|genre| genre.chars().count() > MAX_GENRE_CHARS || genre.contains('\0'))
    {
        errors.0.push(format!(
            "Cada género admite como mucho {MAX_GENRE_CHARS} caracteres, sin el carácter NUL"
        ));
    }
    if errors.0.is_empty() {
        Ok((!cleaned.is_empty()).then_some(cleaned))
    } else {
        Err(errors.0.join("; "))
    }
}

fn validate_integer_total(total: Option<f64>, unit: ProgressUnit) -> Result<(), String> {
    if unit != ProgressUnit::Hours && total.is_some_and(|number| number.fract() != 0.0) {
        Err(format!(
            "El total de progreso para '{}' debe ser un número entero",
            unit_label(unit),
        ))
    } else {
        Ok(())
    }
}

fn parse_unit(value: &str) -> Option<ProgressUnit> {
    match value {
        "episodes" => Some(ProgressUnit::Episodes),
        "chapters" => Some(ProgressUnit::Chapters),
        "volumes" => Some(ProgressUnit::Volumes),
        "minutes" => Some(ProgressUnit::Minutes),
        "percentage" => Some(ProgressUnit::Percentage),
        "hours" => Some(ProgressUnit::Hours),
        "views" => Some(ProgressUnit::Views),
        _ => None,
    }
}

pub(crate) fn unit_label(unit: ProgressUnit) -> &'static str {
    match unit {
        ProgressUnit::Episodes => "episodes",
        ProgressUnit::Chapters => "chapters",
        ProgressUnit::Volumes => "volumes",
        ProgressUnit::Minutes => "minutes",
        ProgressUnit::Percentage => "percentage",
        ProgressUnit::Hours => "hours",
        ProgressUnit::Views => "views",
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::entry_repository::{ExternalRef, ExternalSource, Season};

    const SEASON_ENUM: &str = "Input should be 'winter', 'spring', 'summer' or 'fall'";
    const SEASON_ONLY_ANIME: &str = "Value error, La temporada solo se puede indicar en anime";

    fn form(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        let mut fields: HashMap<String, String> = [("title", "Frieren"), ("status", "watching")]
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        for (key, value) in pairs {
            fields.insert((*key).to_owned(), (*value).to_owned());
        }
        fields
    }

    fn create(pairs: &[(&str, &str)]) -> Result<EntryCreate, String> {
        EntryCreate::parse(form(pairs)).map_err(|error| match error {
            ApiError::Invalid(detail) => detail,
            other => panic!("error inesperado: {other:?}"),
        })
    }

    fn detail<T>(result: Result<T, ApiError>) -> String {
        match result {
            Err(ApiError::Invalid(detail)) => detail,
            Err(other) => panic!("error inesperado: {other:?}"),
            Ok(_) => panic!("se esperaba un 422"),
        }
    }

    #[test]
    fn create_season_accepts_anime_and_treats_empty_as_absent() {
        let entry = create(&[("type", "anime"), ("season", "fall")]).unwrap();
        assert_eq!(entry.season, Some(Season::Fall));
        let entry = create(&[("type", "anime"), ("season", "")]).unwrap();
        assert_eq!(entry.season, None);
        let entry = create(&[("type", "manga"), ("season", "")]).unwrap();
        assert_eq!(entry.season, None);
    }

    #[test]
    fn create_season_rejects_unknown_value_and_non_anime() {
        assert_eq!(
            create(&[("type", "anime"), ("season", "autumn")])
                .err()
                .unwrap(),
            SEASON_ENUM
        );
        assert_eq!(
            create(&[("type", "manga"), ("season", "fall")])
                .err()
                .unwrap(),
            SEASON_ONLY_ANIME
        );
        assert_eq!(
            create(&[("type", "game"), ("season", "winter")])
                .err()
                .unwrap(),
            SEASON_ONLY_ANIME
        );
    }

    #[test]
    fn create_external_ref_accepts_pair_and_treats_empty_as_absent() {
        let entry = create(&[
            ("type", "anime"),
            ("external_source", "anilist"),
            ("external_id", "154587"),
        ])
        .unwrap();
        assert_eq!(
            entry.external_ref,
            Some(ExternalRef {
                source: ExternalSource::AniList,
                id: "154587".into(),
            })
        );
        let entry = create(&[
            ("type", "game"),
            ("external_source", "igdb"),
            ("external_id", "1942"),
        ])
        .unwrap();
        assert_eq!(entry.external_ref.unwrap().source, ExternalSource::Igdb);
        let entry = create(&[
            ("type", "manga"),
            ("external_source", ""),
            ("external_id", ""),
        ])
        .unwrap();
        assert_eq!(entry.external_ref, None);
    }

    #[test]
    fn create_external_ref_rejects_invalid_combinations() {
        let pair = "Value error, external_source y external_id van juntos";
        let invalid_id = "Value error, external_id no es válido";
        let mismatch = "Value error, El origen no corresponde al tipo";
        for (pairs, expected) in [
            (
                vec![("type", "anime"), ("external_source", "anilist")],
                pair,
            ),
            (vec![("type", "anime"), ("external_id", "154587")], pair),
            (
                vec![
                    ("type", "anime"),
                    ("external_source", "anilist"),
                    ("external_id", ""),
                ],
                pair,
            ),
            (
                vec![
                    ("type", "anime"),
                    ("external_source", "mal"),
                    ("external_id", "1"),
                ],
                "Input should be 'anilist', 'igdb' or 'trakt'",
            ),
            (
                vec![
                    ("type", "anime"),
                    ("external_source", "anilist"),
                    ("external_id", "15a"),
                ],
                invalid_id,
            ),
            (
                vec![
                    ("type", "anime"),
                    ("external_source", "anilist"),
                    ("external_id", "-1"),
                ],
                invalid_id,
            ),
            (
                vec![
                    ("type", "anime"),
                    ("external_source", "anilist"),
                    ("external_id", "123456789012345678901234567890123"),
                ],
                invalid_id,
            ),
            (
                vec![
                    ("type", "game"),
                    ("external_source", "anilist"),
                    ("external_id", "1"),
                ],
                mismatch,
            ),
            (
                vec![
                    ("type", "anime"),
                    ("external_source", "igdb"),
                    ("external_id", "1"),
                ],
                mismatch,
            ),
            (
                vec![
                    ("type", "manga"),
                    ("external_source", "igdb"),
                    ("external_id", "1"),
                ],
                mismatch,
            ),
        ] {
            assert_eq!(create(&pairs).err().unwrap(), expected, "{pairs:?}");
        }
        let longest = "1".repeat(32);
        let entry = create(&[
            ("type", "anime"),
            ("external_source", "anilist"),
            ("external_id", &longest),
        ])
        .unwrap();
        assert_eq!(entry.external_ref.unwrap().id, longest);
    }

    fn update(body: Value) -> EntryUpdate {
        match EntryUpdate::parse(body) {
            Ok(update) => update,
            Err(error) => panic!("PUT inválido: {error:?}"),
        }
    }

    #[test]
    fn update_season_absent_null_and_value() {
        let mut absent = update(json!({"title": "Frieren"}));
        absent.apply_type_rules(EntryType::Anime, None).unwrap();
        assert_eq!(absent.season, None);

        let mut cleared = update(json!({"season": null}));
        cleared.apply_type_rules(EntryType::Anime, None).unwrap();
        assert_eq!(cleared.season, Some(None));

        let mut set = update(json!({"season": "spring"}));
        set.apply_type_rules(EntryType::Anime, None).unwrap();
        assert_eq!(set.season, Some(Some(Season::Spring)));

        let mut to_anime = update(json!({"type": "anime", "season": "summer"}));
        to_anime.apply_type_rules(EntryType::Manga, None).unwrap();
        assert_eq!(to_anime.season, Some(Some(Season::Summer)));
    }

    #[test]
    fn update_season_rejects_unknown_value() {
        assert_eq!(
            detail(EntryUpdate::parse(json!({"season": "autumn"}))),
            SEASON_ENUM
        );
        assert_eq!(
            detail(EntryUpdate::parse(json!({"season": 3}))),
            SEASON_ENUM
        );
    }

    #[test]
    fn update_season_with_non_anime_final_type() {
        let mut to_manga = update(json!({"type": "manga", "season": "fall"}));
        assert_eq!(
            detail(to_manga.apply_type_rules(EntryType::Anime, None)),
            SEASON_ONLY_ANIME
        );
        let mut stored_manga = update(json!({"season": "fall"}));
        assert_eq!(
            detail(stored_manga.apply_type_rules(EntryType::Manga, None)),
            SEASON_ONLY_ANIME
        );

        // EC-20: pasar a manga sin season borra la temporada guardada.
        let mut implicit = update(json!({"type": "manga"}));
        implicit.apply_type_rules(EntryType::Anime, None).unwrap();
        assert_eq!(implicit.season, Some(None));
        let mut explicit_null = update(json!({"type": "game", "season": null}));
        explicit_null
            .apply_type_rules(EntryType::Anime, None)
            .unwrap();
        assert_eq!(explicit_null.season, Some(None));
    }

    #[test]
    fn update_ignores_external_fields_and_clears_them_only_across_sources() {
        let mut body = update(json!({"external_source": "igdb", "external_id": "9"}));
        body.apply_type_rules(EntryType::Anime, Some(ExternalSource::AniList))
            .unwrap();
        assert_eq!(body.external_ref, None);

        let mut to_game = update(json!({"type": "game"}));
        to_game
            .apply_type_rules(EntryType::Anime, Some(ExternalSource::AniList))
            .unwrap();
        assert_eq!(to_game.external_ref, Some(None));

        let mut to_manga = update(json!({"type": "manga"}));
        to_manga
            .apply_type_rules(EntryType::Anime, Some(ExternalSource::AniList))
            .unwrap();
        assert_eq!(to_manga.external_ref, None);

        let mut game_to_anime = update(json!({"type": "anime"}));
        game_to_anime
            .apply_type_rules(EntryType::Game, Some(ExternalSource::Igdb))
            .unwrap();
        assert_eq!(game_to_anime.external_ref, Some(None));

        let mut without_ref = update(json!({"type": "game"}));
        without_ref
            .apply_type_rules(EntryType::Anime, None)
            .unwrap();
        assert_eq!(without_ref.external_ref, None);
    }

    #[test]
    fn external_source_follows_entry_type() {
        assert_eq!(
            ExternalSource::for_type(EntryType::Anime),
            ExternalSource::AniList
        );
        assert_eq!(
            ExternalSource::for_type(EntryType::Manga),
            ExternalSource::AniList
        );
        assert_eq!(
            ExternalSource::for_type(EntryType::Game),
            ExternalSource::Igdb
        );
        assert_eq!(ExternalSource::AniList.as_str(), "anilist");
        assert_eq!(ExternalSource::Igdb.as_str(), "igdb");
    }

    #[test]
    fn each_type_accepts_its_unit_and_only_hours_admit_decimals() {
        for (kind, unit, total) in [
            ("anime", "episodes", "12"),
            ("manga", "chapters", "12"),
            ("game", "hours", "12.5"),
            ("game", "hours", ""),
        ] {
            let fields = [
                ("title", "Obra"),
                ("type", kind),
                ("status", "watching"),
                ("progress_unit", unit),
                ("progress_total", total),
            ];
            let fields = fields
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
                .collect();
            let entry = EntryCreate::parse(fields)
                .unwrap_or_else(|error| panic!("{kind} {unit} {total}: {error:?}"));
            assert_eq!(unit_label(entry.progress_unit), unit);
        }
    }
}
