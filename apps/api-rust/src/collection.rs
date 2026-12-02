//! Contrato de validación y paginación de las rutas de colección.

use std::{
    collections::{HashMap, HashSet},
    num::IntErrorKind,
};

use serde::Serialize;
use serde_json::Value;

use crate::{
    entry_repository::{EntryListItem, EntryStatus, EntryType},
    error::ApiError,
    progress::ProgressUnit,
};

const ENTRY_TYPES: &str = "Input should be 'anime', 'manga' or 'game'";
const ENTRY_STATUSES: &str =
    "Input should be 'watching', 'completed', 'on_hold', 'dropped' or 'plan_to_watch'";
const PROGRESS_UNITS: &str =
    "Input should be 'episodes', 'chapters', 'volumes', 'minutes', 'percentage' or 'hours'";
pub(crate) const PROGRESS_LIMIT: &str =
    "El progreso actual no puede ser mayor que el total de progreso";

#[derive(Clone, Copy)]
pub(crate) enum SortField {
    CreatedAt,
    Title,
    Rating,
}

#[derive(Clone, Copy)]
pub(crate) enum SortOrder {
    Ascending,
    Descending,
}

pub(crate) struct ListQuery {
    pub(crate) entry_type: Option<EntryType>,
    pub(crate) search: Option<String>,
    pub(crate) sort_by: SortField,
    pub(crate) sort_order: SortOrder,
    pub(crate) page: i64,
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
        let search = params
            .get("search")
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        let sort_by = errors.field(match params.get("sort_by").map(String::as_str) {
            None | Some("created_at") => Ok(SortField::CreatedAt),
            Some("title") => Ok(SortField::Title),
            Some("rating") => Ok(SortField::Rating),
            Some(_) => Err("Input should be 'created_at', 'title' or 'rating'".into()),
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
            search,
            sort_by: sort_by.ok_or(ApiError::Internal)?,
            sort_order: sort_order.ok_or(ApiError::Internal)?,
            page: page.ok_or(ApiError::Internal)?,
            limit: limit.ok_or(ApiError::Internal)?,
        })
    }
}

#[derive(Serialize)]
pub(crate) struct EntryPage {
    pub(crate) entries: Vec<EntryListItem>,
    pub(crate) total: i64,
    pub(crate) page: i64,
    pub(crate) limit: i64,
    pub(crate) total_pages: i64,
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
        errors.finish()?;
        if let Some(unit) = explicit_unit {
            validate_unit(entry_type, unit).map_err(model_error)?;
            validate_integer_total(progress_total, unit).map_err(model_error)?;
        }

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
        })
    }
}

pub(crate) struct EntryUpdate {
    // El Option exterior representa un campo omitido. El interior distingue JSON null.
    pub(crate) title: Option<Option<String>>,
    pub(crate) entry_type: Option<EntryType>,
    pub(crate) status: Option<EntryStatus>,
    pub(crate) rating: Option<Option<f64>>,
    pub(crate) year: Option<Option<i32>>,
    pub(crate) notes: Option<Option<String>>,
    pub(crate) cover_image: Option<Option<String>>,
    pub(crate) genres: Option<Option<Vec<String>>>,
    pub(crate) progress_unit: Option<Option<ProgressUnit>>,
    pub(crate) progress_total: Option<Option<f64>>,
    pub(crate) current_progress: Option<Option<f64>>,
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
            title: errors.optional(fields.remove("title"), |value| parse_title(string(value)?)),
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
            progress_total: errors.optional(fields.remove("progress_total"), |value| {
                nonnegative(number(value)?)
            }),
            current_progress: errors.optional(fields.remove("current_progress"), |value| {
                nonnegative(number(value)?)
            }),
        };
        errors.finish()?;

        if let (Some(kind), Some(Some(unit))) = (result.entry_type, result.progress_unit) {
            validate_unit(kind, unit).map_err(model_error)?;
        }
        let total = result.progress_total.flatten();
        if let (Some(total), Some(current)) = (total, result.current_progress.flatten())
            && current > total
        {
            return Err(model_error(PROGRESS_LIMIT.to_owned()));
        }
        if let Some(unit) = result.progress_unit.flatten() {
            validate_integer_total(total, unit).map_err(model_error)?;
        }
        Ok(result)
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

fn parse_cover(cover: String) -> Result<String, String> {
    if cover.chars().count() > 500 {
        Err("String should have at most 500 characters".into())
    } else {
        Ok(cover)
    }
}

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
    }
}
