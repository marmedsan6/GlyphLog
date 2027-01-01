//! Validación compartida entre el cuerpo HTTP y las entradas que devuelve el modelo.

use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    collection::{EntryCreate, parse_external_id},
    entry_repository::{EntryStatus, EntryType, ExternalRef, ExternalSource},
    progress::{ProgressUnit, parse_number_string},
};

/// Lo que cabe en la columna de progreso.
const MAX_PROGRESS: f64 = 99_999_999.0;

#[derive(utoipa::ToSchema)]
#[schema(as = ImportParseRequest)]
pub(crate) struct ParseRequest {
    pub(crate) source: Source,
    #[schema(min_length = 10, max_length = 3000000)]
    pub(crate) content: String,
}

#[derive(utoipa::ToSchema, Clone, Copy, PartialEq, Eq)]
#[schema(as = ImportSource, rename_all = "lowercase")]
pub(crate) enum Source {
    Mal,
    Anilist,
    Kitsu,
    Steam,
    Text,
}

impl Source {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Mal => "mal",
            Self::Anilist => "anilist",
            Self::Kitsu => "kitsu",
            Self::Steam => "steam",
            Self::Text => "text",
        }
    }

    fn parse(value: &Value) -> Result<Self, String> {
        match value.as_str() {
            Some("mal") => Ok(Self::Mal),
            Some("anilist") => Ok(Self::Anilist),
            Some("kitsu") => Ok(Self::Kitsu),
            Some("steam") => Ok(Self::Steam),
            Some("text") => Ok(Self::Text),
            _ => Err("Input should be 'mal', 'anilist', 'kitsu', 'steam' or 'text'".into()),
        }
    }
}

impl ParseRequest {
    pub(crate) fn parse(value: Value) -> Result<Self, String> {
        let fields = body_fields(&value)?;
        let mut errors = Vec::new();
        let source = collect(required(fields, "source", Source::parse), &mut errors);
        let content = collect(
            required(fields, "content", |value| {
                let content = string(value)?;
                match content.chars().count() {
                    0..=9 => Err("String should have at least 10 characters".into()),
                    3_000_001.. => Err("String should have at most 3000000 characters".into()),
                    _ => Ok(content),
                }
            }),
            &mut errors,
        );
        match (source, content) {
            (Some(source), Some(content)) => Ok(Self { source, content }),
            _ => Err(errors.join("; ")),
        }
    }
}

pub(crate) fn execute_request(value: Value) -> Result<Vec<ParsedEntry>, String> {
    let fields = body_fields(&value)?;
    let values = required(fields, "entries", |value| {
        let values = value.as_array().ok_or("Input should be a valid list")?;
        if values.len() > 500 {
            return Err(format!(
                "List should have at most 500 items after validation, not {}",
                values.len()
            ));
        }
        Ok(values)
    })?;
    let mut errors = Vec::new();
    let entries = values
        .iter()
        .filter_map(|value| collect(ParsedEntry::parse(value), &mut errors))
        .collect();
    if errors.is_empty() {
        Ok(entries)
    } else {
        Err(errors.join("; "))
    }
}

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = ParsedEntryOutput)]
pub(crate) struct ParsedEntry {
    pub(crate) title: String,
    pub(crate) r#type: EntryType,
    pub(crate) status: EntryStatus,
    #[schema(required, minimum = 1, maximum = 10)]
    pub(crate) rating: Option<i32>,
    #[schema(required, pattern = r"^-?[0-9]+(\.[0-9]+)?(E[+-][0-9]+)?$")]
    pub(crate) current_progress: Option<String>,
    #[schema(required, pattern = r"^-?[0-9]+(\.[0-9]+)?(E[+-][0-9]+)?$")]
    pub(crate) progress_total: Option<String>,
    #[schema(required, minimum = 1900, maximum = 2100)]
    pub(crate) year: Option<i32>,
    #[schema(required, max_length = 1000)]
    pub(crate) notes: Option<String>,
    #[schema(minimum = 0, maximum = 1)]
    pub(crate) confidence: f64,
    /// Id de AniList, si se sabe qué obra es. Solo en anime y manga.
    pub(crate) anilist_id: Option<String>,
}

impl ParsedEntry {
    pub(crate) fn parse(value: &Value) -> Result<Self, String> {
        let fields = value
            .as_object()
            .ok_or("Input should be a valid dictionary or object to extract fields from")?;
        let mut errors = Vec::new();
        let title = collect(required(fields, "title", string), &mut errors);
        let entry_type = collect(
            required(fields, "type", |value| {
                value.as_str().and_then(EntryType::parse).ok_or_else(|| {
                    "Input should be 'anime', 'manga', 'game', 'series' or 'movie'".into()
                })
            }),
            &mut errors,
        );
        let status = collect(
            required(fields, "status", |value| {
                value.as_str().and_then(EntryStatus::parse)
                .ok_or_else(|| "Input should be 'watching', 'completed', 'on_hold', 'dropped' or 'plan_to_watch'".into())
            }),
            &mut errors,
        );
        let rating = collect(
            optional(fields, "rating", |value| integer(value, 1, 10)),
            &mut errors,
        )
        .flatten();
        let current_progress =
            collect(optional(fields, "current_progress", decimal), &mut errors).flatten();
        let progress_total =
            collect(optional(fields, "progress_total", decimal), &mut errors).flatten();
        let year = collect(
            optional(fields, "year", |value| integer(value, 1900, 2100)),
            &mut errors,
        )
        .flatten();
        let notes = collect(
            optional(fields, "notes", |value| {
                let notes = string(value)?;
                if notes.chars().count() > 1000 {
                    return Err("String should have at most 1000 characters".into());
                }
                Ok(notes)
            }),
            &mut errors,
        )
        .flatten();
        let confidence = collect(required(fields, "confidence", confidence), &mut errors);
        let anilist_id = collect(
            optional(fields, "anilist_id", |value| {
                parse_external_id(string(value)?)
            }),
            &mut errors,
        )
        .flatten();
        if let (true, Some(title), Some(entry_type), Some(status), Some(confidence)) =
            (errors.is_empty(), title, entry_type, status, confidence)
        {
            return Ok(Self {
                title,
                r#type: entry_type,
                status,
                rating,
                current_progress,
                progress_total,
                year,
                notes,
                confidence,
                anilist_id,
            });
        }
        Err(errors.join("; "))
    }

    pub(crate) fn external_ref(&self) -> Option<ExternalRef> {
        let id = self.anilist_id.clone()?;
        matches!(self.r#type, EntryType::Anime | EntryType::Manga).then_some(ExternalRef {
            source: ExternalSource::AniList,
            id,
        })
    }

    pub(crate) fn to_entry_create(&self) -> Result<EntryCreate, String> {
        let title = python_trim(&self.title);
        let progress_unit = self.r#type.fixed_unit();
        let movie = self.r#type == EntryType::Movie;
        // Una película se ve de una vez: ni tiene total propio ni se queda a medias.
        let progress_total = match &self.progress_total {
            _ if movie => Some(1.0),
            total => total.as_ref().and_then(|total| total.parse::<f64>().ok()),
        };
        let status = match self.status {
            status if self.r#type.allows(status) => status,
            _ => EntryStatus::PlanToWatch,
        };
        // Lo visto se guarda sin pasar del total. Una película lo saca de su estado.
        let mut current_progress = match &self.current_progress {
            _ if movie => None,
            current => current
                .as_ref()
                .and_then(|current| current.parse::<f64>().ok())
                .filter(|current| current.is_finite())
                .map(|current| current.min(MAX_PROGRESS)),
        };
        if progress_unit != ProgressUnit::Hours {
            current_progress = current_progress.map(f64::trunc);
        }
        if self.r#type != EntryType::Game
            && let Some(total) = progress_total
        {
            current_progress = current_progress.map(|current| current.min(total));
        }
        let mut errors = Vec::new();
        if title.is_empty() || title.chars().count() > 500 {
            let reason = if title.is_empty() {
                "El título no puede estar vacío"
            } else {
                "El título no puede superar los 500 caracteres"
            };
            errors.push(format!(
                "title\n  Value error, {reason} [type=value_error, input_value={}, input_type=str]\n    For further information visit https://errors.pydantic.dev/2.13/v/value_error",
                truncated_repr(&python_repr(title)),
            ));
        }
        if let Some(year) = self.year.filter(|year| *year < 1950) {
            errors.push(format!(
                "year\n  Input should be greater than or equal to 1950 [type=greater_than_equal, input_value={year}, input_type=int]\n    For further information visit https://errors.pydantic.dev/2.13/v/greater_than_equal",
            ));
        }
        if errors.is_empty()
            && progress_unit != ProgressUnit::Hours
            && progress_total.is_some_and(|total| total.fract() != 0.0)
        {
            if progress_total.is_some_and(f64::is_infinite) {
                return Err("cannot convert float infinity to integer".into());
            }
            let unit = match progress_unit {
                ProgressUnit::Episodes => "episodes",
                ProgressUnit::Chapters => "chapters",
                _ => "views",
            };
            // Pydantic muestra 25 caracteres iniciales y 24 finales del diccionario.
            // Las claves intermedias no llegan al mensaje devuelto por FastAPI.
            let prefix: String = format!(
                "{{'title': {}, 'type': <EntryType.{}",
                python_repr(title),
                self.r#type.as_str()
            )
            .chars()
            .take(25)
            .collect();
            errors.push(format!(
                "  Value error, El total de progreso para '{unit}' debe ser un número entero [type=value_error, input_value={prefix}...'), 'cover_image': None}}, input_type=dict]\n    For further information visit https://errors.pydantic.dev/2.13/v/value_error",
            ));
        }
        if !errors.is_empty() {
            let plural = if errors.len() == 1 { "" } else { "s" };
            return Err(format!(
                "{} validation error{plural} for EntryCreate\n{}",
                errors.len(),
                errors.join("\n")
            ));
        }
        Ok(EntryCreate {
            title: title.into(),
            entry_type: self.r#type,
            status,
            rating: self.rating.map(f64::from),
            year: self.year,
            notes: self.notes.as_deref().map(python_trim).map(str::to_owned),
            cover_image: None,
            progress_unit,
            progress_total,
            current_progress,
            season: None,
            external_ref: self.external_ref(),
        })
    }
}

fn body_fields(value: &Value) -> Result<&Map<String, Value>, String> {
    value.as_object().ok_or_else(|| {
        if value.is_null() {
            "Field required".into()
        } else {
            "Input should be a valid dictionary or object to extract fields from".into()
        }
    })
}

fn required<'a, T>(
    fields: &'a Map<String, Value>,
    field: &str,
    parse: impl FnOnce(&'a Value) -> Result<T, String>,
) -> Result<T, String> {
    parse(fields.get(field).ok_or("Field required")?)
}

fn optional<'a, T>(
    fields: &'a Map<String, Value>,
    field: &str,
    parse: impl FnOnce(&'a Value) -> Result<T, String>,
) -> Result<Option<T>, String> {
    fields
        .get(field)
        .filter(|value| !value.is_null())
        .map(parse)
        .transpose()
}

fn collect<T>(value: Result<T, String>, errors: &mut Vec<String>) -> Option<T> {
    match value {
        Ok(value) => Some(value),
        Err(error) => {
            errors.push(error);
            None
        }
    }
}

fn string(value: &Value) -> Result<String, String> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Input should be a valid string".into())
}

pub(crate) fn integer(value: &Value, low: i32, high: i32) -> Result<i32, String> {
    static INTEGER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[+-]?[0-9](?:_?[0-9])*(?:\.0+)?$").expect("regex de entero")
    });
    let number = match value {
        Value::Bool(value) => f64::from(u8::from(*value)),
        Value::Number(number) => {
            let number = number.as_f64().ok_or("Input should be a valid integer")?;
            if number.fract() != 0.0 {
                return Err(
                    "Input should be a valid integer, got a number with a fractional part".into(),
                );
            }
            number
        }
        Value::String(value) => {
            let value = python_trim(value);
            if !INTEGER.is_match(value) {
                return Err(
                    "Input should be a valid integer, unable to parse string as an integer".into(),
                );
            }
            value.replace('_', "").parse::<f64>().map_err(
                |_| "Input should be a valid integer, unable to parse string as an integer",
            )?
        }
        _ => return Err("Input should be a valid integer".into()),
    };
    if number < f64::from(low) {
        Err(format!("Input should be greater than or equal to {low}"))
    } else if number > f64::from(high) {
        Err(format!("Input should be less than or equal to {high}"))
    } else {
        Ok(number as i32)
    }
}

fn confidence(value: &Value) -> Result<f64, String> {
    let value = match value {
        Value::Bool(value) => f64::from(u8::from(*value)),
        Value::Number(number) => number.as_f64().ok_or("Input should be a valid number")?,
        Value::String(value) => parse_number_string(python_trim(value))
            .ok_or("Input should be a valid number, unable to parse string as a number")?,
        _ => return Err("Input should be a valid number".into()),
    };
    if value.is_nan() || value > 1.0 {
        Err("Input should be less than or equal to 1".into())
    } else if value < 0.0 {
        Err("Input should be greater than or equal to 0".into())
    } else {
        Ok(value)
    }
}

fn decimal(value: &Value) -> Result<String, String> {
    static DECIMAL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([+-]?)([0-9]*)(?:\.([0-9]*))?(?:[eE]([+-]?[0-9]+))?$")
            .expect("regex de decimal")
    });
    const PARSE_ERROR: &str = "Input should be a valid decimal";
    let text = match value {
        Value::Number(number) => number.to_string(),
        Value::String(text) => python_trim(text).replace('_', ""),
        _ => {
            return Err(
                "Decimal input should be an integer, float, string or Decimal object".into(),
            );
        }
    };
    let unsigned = text.trim_start_matches(['+', '-']).to_ascii_lowercase();
    if matches!(unsigned.as_str(), "nan" | "snan" | "inf" | "infinity") {
        return Err("Input should be a finite number".into());
    }
    let parts = DECIMAL.captures(&text).ok_or(PARSE_ERROR)?;
    let fraction = parts.get(3).map_or("", |part| part.as_str());
    if parts[2].is_empty() && fraction.is_empty() {
        return Err(PARSE_ERROR.into());
    }
    let exponent = parts
        .get(4)
        .map_or(Ok(0_i64), |part| part.as_str().parse::<i64>())
        .map_err(|_| PARSE_ERROR)?
        .checked_sub(fraction.len() as i64)
        .ok_or(PARSE_ERROR)?;
    let digits = format!("{}{fraction}", &parts[2]);
    let digits = digits.trim_start_matches('0');
    let negative = &parts[1] == "-";
    if negative && !digits.is_empty() {
        return Err("Input should be greater than or equal to 0".into());
    }
    let digits = if digits.is_empty() { "0" } else { digits };
    // Decimal.__str__ conserva la escala, incluido el signo del cero.
    let adjusted = exponent
        .checked_add(digits.len() as i64 - 1)
        .ok_or(PARSE_ERROR)?;
    let sign = if negative { "-" } else { "" };
    if exponent > 0 || adjusted < -6 {
        let (first, rest) = digits.split_at(1);
        let mantissa = if rest.is_empty() {
            first.to_owned()
        } else {
            format!("{first}.{rest}")
        };
        Ok(format!("{sign}{mantissa}E{adjusted:+}"))
    } else if exponent == 0 {
        Ok(format!("{sign}{digits}"))
    } else {
        let point = adjusted + 1;
        if point > 0 {
            let (left, right) = digits.split_at(point as usize);
            Ok(format!("{sign}{left}.{right}"))
        } else {
            Ok(format!("{sign}0.{}{digits}", "0".repeat((-point) as usize)))
        }
    }
}

pub(crate) fn is_python_whitespace(character: char) -> bool {
    character.is_whitespace() || matches!(character, '\u{001c}'..='\u{001f}')
}

pub(crate) fn python_trim(text: &str) -> &str {
    text.trim_matches(is_python_whitespace)
}

pub(crate) fn python_repr(value: &str) -> String {
    let quote = if value.contains('\'') && !value.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut repr = String::new();
    repr.push(quote);
    for character in value.chars() {
        match character {
            '\\' => repr.push_str("\\\\"),
            '\n' => repr.push_str("\\n"),
            '\r' => repr.push_str("\\r"),
            '\t' => repr.push_str("\\t"),
            c if c == quote => {
                repr.push('\\');
                repr.push(c);
            }
            c if c.is_control() && c <= '\u{ff}' => repr.push_str(&format!("\\x{:02x}", c as u32)),
            c => repr.push(c),
        }
    }
    repr.push(quote);
    repr
}

fn truncated_repr(value: &str) -> String {
    if value.chars().count() <= 50 {
        return value.into();
    }
    let prefix: String = value.chars().take(25).collect();
    let suffix: String = value
        .chars()
        .rev()
        .take(24)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}...{suffix}")
}
