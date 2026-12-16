//! Herramientas de chat. El propietario se obtiene del JWT, nunca del modelo.

use std::{collections::HashMap, sync::LazyLock};

use serde_json::{Map, Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use rust_decimal::Decimal;

use crate::{
    chat_bedrock::ToolCall,
    collection::{EntryCreate, EntryUpdate, ListQuery, SortField, SortOrder, repr},
    collection_service,
    entry_repository::{self, Entry, EntryStatus, EntryType},
    entry_service,
    error::ApiError,
    progress::ProgressUpdate,
};

const SEARCH: &str = r#"Busca entradas en la colección del usuario por título (subcadena, sin distinguir mayúsculas). Sin `query`, o con una cadena vacía, devuelve las 50 entradas más recientes.

Cada línea trae título, tipo, estado, nota, progreso y `entry_id`. Úsala cuando necesites el estado actual de una entrada o no sepas su título exacto antes de usar `update_entry`.

Si no hay coincidencias devuelve «El usuario no tiene entradas que coincidan.»"#;

const CREATE: &str = r#"Añade una obra nueva a la colección del usuario. Úsala solo cuando el usuario pida añadir algo que todavía no está en su colección; si ya está, usa `update_entry`.

Obligatorios:
- title: título de la obra.
- type: "anime", "manga" o "game".
- status: "watching" (viendo, leyendo o jugando), "completed", "on_hold", "dropped" o "plan_to_watch".

Opcionales. Inclúyelos solo si el usuario los da y no los inventes:
- rating: nota de 1 a 10.
- year: año de estreno.
- notes: notas del usuario.
- genres: lista de géneros.
- progress_total: número total de episodios (anime), capítulos (manga) u horas (juego).
- current_progress: por dónde va el usuario, en esa misma unidad.

Ejemplo: «añade Frieren, voy por el episodio 5 y le doy un 9» → {"title": "Frieren", "type": "anime", "status": "watching", "rating": 9, "current_progress": 5}

Devuelve la entrada creada con sus datos finales, o «No se pudo crear la entrada: <motivo>»."#;

const UPDATE: &str = r#"Cambia campos de una entrada que ya está en la colección del usuario. Solo se modifican los campos que incluyas: los que omitas se quedan como están, así que no repitas los valores actuales ni envíes null.

- entry_id (obligatorio): el `entry_id` de la entrada. Si no lo tienes, pon el título tal como aparece en la colección.
- status: "watching", "completed", "on_hold", "dropped" o "plan_to_watch".
- rating: nota de 1 a 10.
- current_progress: por dónde va ahora el usuario (episodio, capítulo u horas). Si alcanza el total, la entrada pasa a "completed".
- progress_total: número total de episodios, capítulos u horas.
- notes: texto que sustituye a las notas actuales; "" las borra.
- genres: lista que sustituye a los géneros actuales.

Ejemplo: «ya voy por el episodio 12 de Frieren» → {"entry_id": "Frieren", "current_progress": 12}

Devuelve la entrada con sus datos finales, o «No se pudo actualizar la entrada: <motivo>»."#;

/// Campos de cada herramienta: nombre, tipo JSON y si es opcional. Un campo opcional
/// puede omitirse; en `update_entry` omitirlo, o enviarlo como null, lo deja sin cambios.
const SEARCH_FIELDS: &[(&str, &str, bool)] = &[("query", "string", true)];
const CREATE_FIELDS: &[(&str, &str, bool)] = &[
    ("title", "string", false),
    ("type", "string", false),
    ("status", "string", false),
    ("rating", "number", true),
    ("year", "integer", true),
    ("notes", "string", true),
    ("genres", "array", true),
    ("progress_total", "number", true),
    ("current_progress", "number", true),
];
const UPDATE_FIELDS: &[(&str, &str, bool)] = &[
    ("entry_id", "string", false),
    ("status", "string", true),
    ("rating", "number", true),
    ("current_progress", "number", true),
    ("progress_total", "number", true),
    ("notes", "string", true),
    ("genres", "array", true),
];

/// Origen con el que el chat registra el progreso en el historial.
const PROGRESS_SOURCE: &str = "glyphai";

pub(crate) static DEFINITIONS: LazyLock<Vec<Value>> = LazyLock::new(|| {
    [
        ("search_collection", SEARCH, SEARCH_FIELDS),
        ("create_entry", CREATE, CREATE_FIELDS),
        ("update_entry", UPDATE, UPDATE_FIELDS),
    ]
    .into_iter()
    .map(|(name, description, fields)| {
        let properties = fields
            .iter()
            .map(|&(field, kind, _)| {
                let schema = if kind == "array" {
                    json!({"type": kind, "items": {"type": "string"}})
                } else {
                    json!({"type": kind})
                };
                (field.to_owned(), schema)
            })
            .collect::<Map<_, _>>();
        let required = fields
            .iter()
            .filter(|(_, _, optional)| !optional)
            .map(|(field, _, _)| field)
            .collect::<Vec<_>>();
        json!({"name": name, "description": description,
               "input_schema": {"type": "object", "properties": properties, "required": required}})
    })
    .collect()
});

pub(crate) async fn execute(db: &PgPool, user: Uuid, call: ToolCall) -> Result<Value, ApiError> {
    let fields = match call.name.as_str() {
        "search_collection" => SEARCH_FIELDS,
        "create_entry" => CREATE_FIELDS,
        "update_entry" => UPDATE_FIELDS,
        _ => {
            return Ok(result(
                &call,
                format!(
                    "Error: {} is not a valid tool, try one of [search_collection, create_entry, update_entry].",
                    call.name
                ),
            ));
        }
    };
    let args = match tool_arguments(&call, fields) {
        Ok(args) => args,
        Err(detail) => return Ok(result(&call, detail)),
    };
    let content = match call.name.as_str() {
        "search_collection" => search(db, user, args["query"].as_str()).await?,
        "create_entry" => match create(db, user, &args).await {
            Ok(entry) => format!("Entrada creada: {}", describe(&entry)),
            Err(error) => format!("No se pudo crear la entrada: {error}"),
        },
        _ => match update(db, user, args).await {
            Ok(entry) => format!("Entrada actualizada: {}", describe(&entry)),
            Err(error) => format!("No se pudo actualizar la entrada: {error}"),
        },
    };
    Ok(result(&call, content))
}

fn result(call: &ToolCall, content: String) -> Value {
    json!({"type": "tool_result", "tool_use_id": call.id, "content": content})
}

fn tool_arguments(call: &ToolCall, fields: &[(&str, &str, bool)]) -> Result<Value, String> {
    let mut errors = Vec::new();
    let mut args = Map::new();
    for &(field, kind, nullable) in fields {
        let Some(value) = call.input.get(field) else {
            if !nullable {
                errors.push(format!("{field}: Field required"));
            }
            continue;
        };
        let value =
            Ok::<_, &str>(value).and_then(|value| match kind {
                _ if nullable && value.is_null() => Ok(Value::Null),
                "string" if value.is_string() => Ok(value.clone()),
                "number" => {
                    if let Some(number) = value.as_f64() {
                        Ok(json!(number))
                    } else if let Some(boolean) = value.as_bool() {
                        Ok(json!(u8::from(boolean)))
                    } else if let Some(number) = value
                        .as_str()
                        .and_then(|text| text.trim().parse::<f64>().ok())
                        .filter(|n| n.is_finite())
                    {
                        Ok(json!(number))
                    } else if value.is_string() {
                        Err("Input should be a valid number, unable to parse string as a number")
                    } else {
                        Err("Input should be a valid number")
                    }
                }
                "integer" => {
                    let number = crate::import_input::integer(value, i32::MIN, i32::MAX)
                        .map_err(|_| if value.is_string() {
                            "Input should be a valid integer, unable to parse string as an integer"
                        } else {
                            "Input should be a valid integer"
                        })?;
                    Ok(json!(number))
                }
                "array"
                    if value
                        .as_array()
                        .is_some_and(|items| items.iter().all(Value::is_string)) =>
                {
                    Ok(value.clone())
                }
                "array" => Err("Input should be a valid list"),
                _ => Err("Input should be a valid string"),
            });
        match value {
            Ok(value) => {
                args.insert(field.into(), value);
            }
            Err(error) => errors.push(format!("{field}: {error}")),
        }
    }
    if errors.is_empty() {
        Ok(Value::Object(args))
    } else {
        Err(format!(
            "Error invoking tool '{}' with kwargs {} with error:\n {}\n Please fix the error and try again.",
            call.name,
            python_repr(&call.input),
            errors.join("\n ")
        ))
    }
}

fn python_repr(value: &Value) -> String {
    match value {
        Value::String(value) => repr(value),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Array(values) => format!(
            "[{}]",
            values
                .iter()
                .map(python_repr)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Object(fields) => format!(
            "{{{}}}",
            fields
                .iter()
                .map(|(key, value)| format!("{}: {}", repr(key), python_repr(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Number(number) => number.to_string(),
    }
}

async fn search(db: &PgPool, user: Uuid, query: Option<&str>) -> Result<String, ApiError> {
    let params = ListQuery {
        entry_type: None,
        search: query.filter(|query| !query.is_empty()).map(str::to_owned),
        sort_by: SortField::CreatedAt,
        sort_order: SortOrder::Descending,
        page: 1,
        limit: 50,
    };
    let rows = entry_repository::list_owned(&mut *db.acquire().await?, user, &params, 0).await?;
    if rows.is_empty() {
        return Ok("El usuario no tiene entradas que coincidan.".into());
    }
    Ok(rows
        .iter()
        .map(|entry| {
            format!(
                "{} — entry_id: {}",
                summary(
                    &entry.title,
                    entry.r#type,
                    entry.status,
                    entry.rating,
                    entry.current_progress,
                    entry.progress_total,
                ),
                entry.id
            )
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

async fn create(db: &PgPool, user: Uuid, args: &Value) -> Result<Entry, String> {
    let kind = args["type"].as_str().ok_or("Falta type")?;
    let status = args["status"].as_str().ok_or("Falta status")?;
    EntryType::parse(kind).ok_or_else(|| format!("{} is not a valid EntryType", repr(kind)))?;
    EntryStatus::parse(status)
        .ok_or_else(|| format!("{} is not a valid EntryStatus", repr(status)))?;
    let mut fields = HashMap::new();
    for key in [
        "title",
        "type",
        "status",
        "rating",
        "year",
        "notes",
        "progress_total",
    ] {
        match &args[key] {
            Value::String(value) => {
                fields.insert(key.into(), value.clone());
            }
            Value::Number(value) => {
                fields.insert(key.into(), value.to_string());
            }
            _ => {}
        }
    }
    let mut data = EntryCreate::parse(fields).map_err(error_text)?;
    if args["notes"].as_str() == Some("") {
        data.notes = Some(String::new());
    }
    let progress = progress_update(&args["current_progress"])?;
    let mut tx = db
        .begin()
        .await
        .map_err(ApiError::from)
        .map_err(error_text)?;
    let mut entry = collection_service::create_owned(&mut tx, user, data)
        .await
        .map_err(error_text)?;
    if args["genres"].is_array() {
        let genres = EntryUpdate::parse(json!({"genres": args["genres"]})).map_err(error_text)?;
        entry = collection_service::update_owned(&mut tx, user, entry.id, genres)
            .await
            .map_err(error_text)?;
    }
    // Empezar en cero no es un avance: el historial solo recoge progreso real.
    if let Some(progress) = progress.filter(|_| args["current_progress"].as_f64() != Some(0.0)) {
        entry = entry_service::record_owned(&mut tx, user, PROGRESS_SOURCE, entry.id, &progress)
            .await
            .map_err(error_text)?;
    }
    tx.commit()
        .await
        .map_err(ApiError::from)
        .map_err(error_text)?;
    Ok(entry)
}

async fn update(db: &PgPool, user: Uuid, mut args: Value) -> Result<Entry, String> {
    let reference = args["entry_id"].take();
    let reference = reference.as_str().ok_or("Falta entry_id")?;
    let progress = progress_update(&args["current_progress"])?;
    // Un campo omitido o null no cambia: así el modelo no borra lo que no menciona.
    let mut changes = args.as_object().cloned().unwrap_or_default();
    changes.retain(|key, value| key != "current_progress" && !value.is_null());
    if let Some(status) = changes.get("status").and_then(Value::as_str) {
        EntryStatus::parse(status)
            .ok_or_else(|| format!("{} is not a valid EntryStatus", repr(status)))?;
    }
    if changes.is_empty() && progress.is_none() {
        return Err("no has indicado ningún campo que cambiar.".into());
    }
    let changes = (!changes.is_empty())
        .then(|| EntryUpdate::parse(Value::Object(changes)))
        .transpose()
        .map_err(error_text)?;
    let mut tx = db
        .begin()
        .await
        .map_err(ApiError::from)
        .map_err(error_text)?;
    let id = resolve_entry(&mut tx, user, reference).await?;
    let mut entry = None;
    if let Some(changes) = changes {
        entry = Some(
            collection_service::update_owned(&mut tx, user, id, changes)
                .await
                .map_err(error_text)?,
        );
    }
    if let Some(progress) = progress {
        entry = Some(
            entry_service::record_owned(&mut tx, user, PROGRESS_SOURCE, id, &progress)
                .await
                .map_err(error_text)?,
        );
    }
    tx.commit()
        .await
        .map_err(ApiError::from)
        .map_err(error_text)?;
    entry.ok_or_else(|| "Internal server error".into())
}

fn progress_update(value: &Value) -> Result<Option<ProgressUpdate>, String> {
    if value.is_null() {
        return Ok(None);
    }
    // Llegar al total en el chat equivale a terminarla: la web lo pregunta, aquí no hay diálogo.
    ProgressUpdate::parse(json!({"new_value": value, "mark_completed": true}))
        .map(Some)
        .map_err(|error| format!("current_progress: {error}"))
}

/// Acepta un `entry_id` o, si el modelo no lo tiene, el título de la entrada.
async fn resolve_entry(
    tx: &mut sqlx::PgConnection,
    user: Uuid,
    reference: &str,
) -> Result<Uuid, String> {
    if let Ok(id) = Uuid::parse_str(reference.trim()) {
        return Ok(id);
    }
    let title = reference.trim();
    if title.is_empty() {
        return Err("Falta entry_id".into());
    }
    let params = ListQuery {
        entry_type: None,
        search: Some(title.to_owned()),
        sort_by: SortField::CreatedAt,
        sort_order: SortOrder::Descending,
        page: 1,
        limit: 50,
    };
    let rows = entry_repository::list_owned(&mut *tx, user, &params, 0)
        .await
        .map_err(ApiError::from)
        .map_err(error_text)?;
    let exact = rows
        .iter()
        .filter(|row| row.title.to_lowercase() == title.to_lowercase())
        .collect::<Vec<_>>();
    match (exact.as_slice(), rows.as_slice()) {
        ([row], _) => Ok(row.id),
        ([], [row]) => Ok(row.id),
        ([], []) => Err(format!(
            "no hay ninguna entrada con el título {}. Usa search_collection para buscarla.",
            repr(title)
        )),
        _ => Err(format!(
            "hay varias entradas que coinciden con {}. Pasa su entry_id:\n{}",
            repr(title),
            rows.iter()
                .map(|row| format!(
                    "{} [{}] — entry_id: {}",
                    row.title,
                    row.r#type.as_str(),
                    row.id
                ))
                .collect::<Vec<_>>()
                .join("\n")
        )),
    }
}

fn describe(entry: &Entry) -> String {
    summary(
        &entry.title,
        entry.r#type,
        entry.status,
        entry.rating,
        entry.current_progress,
        entry.progress_total,
    )
}

fn summary(
    title: &str,
    kind: EntryType,
    status: EntryStatus,
    rating: Option<Decimal>,
    current: Option<Decimal>,
    total: Option<Decimal>,
) -> String {
    let rating = rating.map_or_else(
        || "sin nota".into(),
        |rating| format!("nota {}/10", rating.normalize()),
    );
    let progress = match (current, total) {
        (None, None) => "sin progreso".into(),
        (current, total) => format!(
            "progreso {}/{}",
            current.unwrap_or_default().normalize(),
            total.map_or_else(|| "?".into(), |total| total.normalize().to_string())
        ),
    };
    format!(
        "{title} [{}] — {} — {rating} — {progress}",
        kind.as_str(),
        status.as_str()
    )
}

fn error_text(error: ApiError) -> String {
    match error {
        ApiError::NotFound => "404: Entrada no encontrada".into(),
        ApiError::Conflict(detail) => format!("409: {detail}"),
        ApiError::Invalid(detail) => detail,
        other => {
            eprintln!("GlyphAI: fallo al escribir una entrada: {other:?}");
            "Internal server error".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(name: &str, input: Value) -> ToolCall {
        ToolCall {
            id: "t1".into(),
            name: name.into(),
            input,
        }
    }

    #[test]
    fn update_requires_only_the_entry() {
        let update = DEFINITIONS
            .iter()
            .find(|tool| tool["name"] == "update_entry")
            .unwrap();
        assert_eq!(update["input_schema"]["required"], json!(["entry_id"]));
        let create = DEFINITIONS
            .iter()
            .find(|tool| tool["name"] == "create_entry")
            .unwrap();
        assert_eq!(
            create["input_schema"]["required"],
            json!(["title", "type", "status"])
        );
        assert_eq!(
            create["input_schema"]["properties"]["current_progress"],
            json!({"type": "number"})
        );
    }

    #[test]
    fn omitted_optional_fields_are_not_sent_as_null() {
        let args = tool_arguments(
            &call(
                "update_entry",
                json!({"entry_id": "Frieren", "current_progress": "12"}),
            ),
            UPDATE_FIELDS,
        )
        .unwrap();
        assert_eq!(
            args,
            json!({"entry_id": "Frieren", "current_progress": 12.0})
        );
        let missing = tool_arguments(&call("update_entry", json!({})), UPDATE_FIELDS);
        assert!(missing.unwrap_err().contains("entry_id: Field required"));
    }

    #[test]
    fn summary_shows_the_final_state() {
        assert_eq!(
            summary(
                "Frieren",
                EntryType::Anime,
                EntryStatus::Watching,
                Some(Decimal::new(90, 1)),
                Some(Decimal::new(1200, 2)),
                None,
            ),
            "Frieren [anime] — watching — nota 9/10 — progreso 12/?"
        );
        assert_eq!(
            summary(
                "Hades",
                EntryType::Game,
                EntryStatus::PlanToWatch,
                None,
                None,
                None
            ),
            "Hades [game] — plan_to_watch — sin nota — sin progreso"
        );
    }
}
