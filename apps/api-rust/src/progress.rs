//! Validación del progreso y reglas compartidas de su registro.

use crate::{
    entry_repository::{Entry, EntryStatus, EntryType, ReleaseStatus},
    work::aired_episodes,
};

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::Value;

const PRECISION: &str = "Value error, El valor de progreso debe tener como máximo 2 decimales";
const NONNEGATIVE: &str = "Input should be greater than or equal to 0";
const NO_UNIT: &str = "Esta entrada no tiene configurado el seguimiento de progreso.";
pub(crate) const WHOLE_UNIT: &str =
    "El progreso en episodios y capítulos debe ser un número entero";

#[derive(utoipa::ToSchema, Serialize, sqlx::Type, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "progress_unit", rename_all = "snake_case")]
pub(crate) enum ProgressUnit {
    Episodes,
    Chapters,
    Volumes,
    Minutes,
    Percentage,
    Hours,
    /// Visionados de una película: 0 o 1.
    Views,
}

#[derive(utoipa::ToSchema, Debug)]
#[schema(as = ProgressUpdateRequest)]
pub(crate) struct ProgressUpdate {
    /// Entero salvo para horas. También admite texto numérico y booleanos (0 o 1).
    #[schema(rename = "new_value", minimum = 0, multiple_of = 0.01)]
    value: f64,
    #[schema(max_length = 1000)]
    pub(crate) note: Option<String>,
    /// También se aceptan 0, 1 y las formas de texto de parse_bool.
    #[schema(required = false, default = false)]
    mark_completed: bool,
    #[schema(nullable = false)]
    pub(crate) status: Option<EntryStatus>,
}

impl ProgressUpdate {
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
        let number = parse_number(fields.get("new_value"));
        let note = parse_note(fields.remove("note"));
        let mark_completed = parse_bool(fields.get("mark_completed"));
        let status = fields
            .get("status")
            .map(|value| {
                value
                    .as_str()
                    .and_then(EntryStatus::parse)
                    .ok_or("Estado no válido")
            })
            .transpose()?;

        // FastAPI reúne los errores de los campos, en el orden de su esquema.
        match (number, note, mark_completed) {
            (Ok(value), Ok(note), Ok(mark_completed)) => Ok(Self {
                value,
                note,
                mark_completed,
                status,
            }),
            (number, note, mark_completed) => {
                let details = [number.err(), note.err(), mark_completed.err()];
                Err(details.into_iter().flatten().collect::<Vec<_>>().join("; "))
            }
        }
    }

    pub(crate) fn validate(
        &self,
        unit: ProgressUnit,
        kind: EntryType,
        total: Option<Decimal>,
    ) -> Result<Decimal, String> {
        if unit != ProgressUnit::Hours && self.value.fract() != 0.0 {
            return Err(WHOLE_UNIT.into());
        }
        let value = self
            .decimal()
            .filter(|value| *value < Decimal::from(100_000_000))
            .ok_or("El progreso supera el máximo permitido")?;
        if kind != EntryType::Game
            && let Some(total) = total
            && value > total
        {
            return Err(format!(
                "El progreso actual no puede ser mayor que el total de progreso ({total})"
            ));
        }
        Ok(value)
    }

    pub(crate) fn wants_completion(&self, total: Option<Decimal>) -> bool {
        self.mark_completed && total.is_some() && self.decimal() == total
    }

    pub(crate) fn decimal(&self) -> Option<Decimal> {
        Decimal::from_str_exact(&format!("{:.2}", self.value)).ok()
    }
}

/// Todos los clientes pasan por aquí. Deshacer puede restaurar explícitamente
/// el estado anterior y mark_completed sigue funcionando incluso al repetir valor.
pub(crate) fn status_after_progress(
    entry: &Entry,
    kind: EntryType,
    current: Option<Decimal>,
    total: Option<Decimal>,
    explicit: Option<EntryStatus>,
    mark_completed: bool,
) -> EntryStatus {
    // En una película el progreso y el estado dicen lo mismo: vista o no.
    if kind == EntryType::Movie {
        return if current.is_some_and(|value| !value.is_zero()) {
            EntryStatus::Completed
        } else {
            let status = explicit.unwrap_or(entry.status);
            if status == EntryStatus::Completed || !kind.allows(status) {
                EntryStatus::PlanToWatch
            } else {
                status
            }
        };
    }
    if let Some(status) = explicit {
        return status;
    }
    if mark_completed {
        return EntryStatus::Completed;
    }
    let Some(value) = current.filter(|_| current != entry.current_progress) else {
        return entry.status;
    };
    if kind != EntryType::Game
        && kind == entry.r#type
        && entry.release_status == Some(ReleaseStatus::Finished)
        && Some(value) == total
    {
        EntryStatus::Completed
    } else if value > entry.current_progress.unwrap_or_default()
        && matches!(entry.status, EntryStatus::PlanToWatch | EntryStatus::OnHold)
    {
        EntryStatus::Watching
    } else {
        entry.status
    }
}

/// Un episodio anunciado no se puede marcar. Lo que ya estaba marcado se queda, y bajar
/// siempre se puede.
pub(crate) fn check_aired(
    entry: &Entry,
    kind: EntryType,
    current: Option<Decimal>,
    now: DateTime<Utc>,
) -> Result<(), String> {
    let (Some(seasons), Some(value)) = (&entry.seasons, current) else {
        return Ok(());
    };
    let aired = aired_episodes(seasons, now);
    if kind == EntryType::Series
        && entry.r#type == kind
        && value > entry.current_progress.unwrap_or_default()
        && value > Decimal::from(aired)
    {
        return Err(format!(
            "Ese episodio todavía no se ha emitido. De momento van {aired}."
        ));
    }
    Ok(())
}

pub(crate) fn progress_unit(unit: Option<ProgressUnit>) -> Result<ProgressUnit, String> {
    unit.ok_or_else(|| NO_UNIT.into())
}

fn parse_number(value: Option<&Value>) -> Result<f64, &'static str> {
    let value = parse_nonnegative_float(value.ok_or("Field required")?)?;
    if format!("{value:.2}").parse::<f64>().ok() != Some(value) {
        return Err(PRECISION);
    }
    Ok(value)
}

pub(crate) fn parse_nonnegative_float(value: &Value) -> Result<f64, &'static str> {
    let value = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(number) => parse_number_string(number),
        Value::Bool(value) => Some(f64::from(u8::from(*value))),
        _ => return Err("Input should be a valid number"),
    }
    .ok_or("Input should be a valid number, unable to parse string as a number")?;

    if value.is_nan() || value < 0.0 {
        return Err(NONNEGATIVE);
    }
    Ok(value)
}

pub(crate) fn parse_number_string(value: &str) -> Option<f64> {
    let value = value.trim();
    if !value.contains('_') {
        return value.parse().ok();
    }
    let bytes = value.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'_'
            && !(index > 0
                && bytes[index - 1].is_ascii_digit()
                && bytes.get(index + 1).is_some_and(u8::is_ascii_digit))
        {
            return None;
        }
    }
    value.replace('_', "").parse().ok()
}

fn parse_note(value: Option<Value>) -> Result<Option<String>, &'static str> {
    match value {
        Some(Value::String(note)) if note.chars().count() > 1000 => {
            Err("String should have at most 1000 characters")
        }
        Some(Value::String(note)) => Ok(Some(note)),
        None | Some(Value::Null) => Ok(None),
        _ => Err("Input should be a valid string"),
    }
}

fn parse_bool(value: Option<&Value>) -> Result<bool, &'static str> {
    match value {
        None => Ok(false),
        Some(Value::Bool(flag)) => Ok(*flag),
        Some(Value::Number(number)) => match number.as_f64() {
            Some(0.0) => Ok(false),
            Some(1.0) => Ok(true),
            Some(number) if number.fract() == 0.0 => {
                Err("Input should be a valid boolean, unable to interpret input")
            }
            _ => Err("Input should be a valid boolean"),
        },
        Some(Value::String(text)) => match text.to_ascii_lowercase().as_str() {
            "0" | "off" | "f" | "false" | "n" | "no" => Ok(false),
            "1" | "on" | "t" | "true" | "y" | "yes" => Ok(true),
            _ => Err("Input should be a valid boolean, unable to interpret input"),
        },
        _ => Err("Input should be a valid boolean"),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::json;

    use super::*;

    #[test]
    fn rejects_fractional_episodes() {
        let progress = ProgressUpdate::parse(json!({"new_value": 1.25})).unwrap();
        assert_eq!(
            progress.validate(ProgressUnit::Episodes, EntryType::Anime, None),
            Err(WHOLE_UNIT.into())
        );
    }

    #[test]
    fn aggregates_invalid_body_fields_in_schema_order() {
        let error = ProgressUpdate::parse(json!({
            "new_value": -1, "mark_completed": null, "note": false
        }))
        .unwrap_err();
        assert_eq!(
            error,
            format!(
                "{NONNEGATIVE}; Input should be a valid string; Input should be a valid boolean"
            )
        );
    }

    #[test]
    fn recognizes_nullable_and_missing_optional_fields() {
        let progress = ProgressUpdate::parse(json!({"new_value": "0", "note": null})).unwrap();
        assert_eq!(progress.decimal(), Some(Decimal::ZERO));
        assert_eq!(progress.note, None);
        assert!(!progress.mark_completed);
        assert_eq!(progress_unit(None), Err(NO_UNIT.into()));
    }

    #[test]
    fn matches_completion_and_precision_at_the_boundary() {
        let progress =
            ProgressUpdate::parse(json!({"new_value": 1.25, "mark_completed": true})).unwrap();
        assert!(progress.wants_completion(Some(Decimal::new(125, 2))));
        assert!(!progress.wants_completion(None));
        let progress =
            ProgressUpdate::parse(json!({"new_value": 1.1, "mark_completed": true})).unwrap();
        assert!(progress.wants_completion(Some(Decimal::new(110, 2))));
        assert_eq!(
            ProgressUpdate::parse(json!({"new_value": 1.234})).unwrap_err(),
            PRECISION
        );
    }

    #[test]
    fn preserves_legacy_coercion_for_numbers_and_boolean_errors() {
        let progress =
            ProgressUpdate::parse(json!({"new_value": " 1_000.29 ", "mark_completed": "yes"}))
                .unwrap();
        assert_eq!(progress.decimal(), Some(Decimal::new(100_029, 2)));
        assert!(progress.mark_completed);
        assert!(ProgressUpdate::parse(json!({"new_value": "1__0"})).is_err());
        assert_eq!(
            ProgressUpdate::parse(json!({"new_value": 0, "mark_completed": 2.1})).unwrap_err(),
            "Input should be a valid boolean"
        );
    }

    #[test]
    fn rejects_special_numbers_and_misplaced_digit_separators() {
        assert_eq!(
            ProgressUpdate::parse(json!({"new_value": "NaN"})).unwrap_err(),
            NONNEGATIVE
        );
        for number in ["_1", "x_1"] {
            assert_eq!(
                ProgressUpdate::parse(json!({"new_value": number})).unwrap_err(),
                "Input should be a valid number, unable to parse string as a number"
            );
        }
    }

    #[test]
    fn rejects_integer_completion_flags_other_than_zero_and_one() {
        assert_eq!(
            ProgressUpdate::parse(json!({"new_value": 0, "mark_completed": 2})).unwrap_err(),
            "Input should be a valid boolean, unable to interpret input"
        );
    }

    proptest! {
        #[test]
        fn centesimal_values_roundtrip_as_exact_decimals(cents in 0i64..10_000_000_000) {
            let json = format!(r#"{{"new_value": {}}}"#, cents as f64 / 100.0);
            let progress = ProgressUpdate::parse(serde_json::from_str(&json).unwrap()).unwrap();
            prop_assert_eq!(progress.decimal(), Some(Decimal::new(cents, 2)));
        }
    }
}
