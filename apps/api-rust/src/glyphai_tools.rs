//! Herramientas de chat. El propietario se obtiene del JWT, nunca del modelo.

use std::{collections::HashMap, sync::LazyLock};

use serde_json::{Map, Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    chat_bedrock::ToolCall,
    collection::{EntryCreate, EntryUpdate, ListQuery, SortField, SortOrder, repr},
    collection_service,
    entry_repository::{self, EntryStatus, EntryType},
    error::ApiError,
};

const SEARCH: &str = r#"Consulta la colección del usuario (anime/manga/juegos).

        Devuelve las entradas del usuario, opcionalmente filtradas por título
        (búsqueda por subcadena). Úsala para responder preguntas sobre qué está
        viendo/leyendo/jugando el usuario, o para localizar una entrada antes de
        actualizarla.

        Args:
            query: Texto opcional para filtrar por título. Vacío devuelve todas.

Devuelve el `entry_id` de cada entrada para usarlo con `update_entry`."#;

const CREATE: &str = r#"Crea una entrada nueva en la colección del usuario.

        Úsala cuando el usuario pida añadir un anime/manga/videojuego a su
        colección.

        Args:
            title: Título de la obra.
            type: Uno de "anime", "manga" o "game".
            status: Uno de "watching", "completed", "on_hold", "dropped", "plan_to_watch".
            rating: Puntuación 1-10, o None si no se indica.
            year: Año de publicación, o None.
            notes: Notas libres, o None.
            genres: Lista de géneros, o None."#;

const UPDATE: &str = r#"Actualiza campos de una entrada existente de la colección.

        Úsala cuando el usuario pida cambiar el estado, rating, progreso o notas
        de una entrada que ya existe. Primero localiza la entrada con
        `search_collection` para obtener su `entry_id`.

        Args:
            entry_id: UUID de la entrada a actualizar.
            status: Nuevo estado (watching/completed/on_hold/dropped/plan_to_watch), o None.
            rating: Nueva puntuación 1-10, o None.
            current_progress: Nuevo progreso actual, o None.
            notes: Nuevas notas, o None.
            genres: Nueva lista de géneros, o None."#;

const SEARCH_FIELDS: &[(&str, &str, bool)] = &[("query", "string", true)];
const CREATE_FIELDS: &[(&str, &str, bool)] = &[
    ("title", "string", false),
    ("type", "string", false),
    ("status", "string", false),
    ("rating", "number", true),
    ("year", "integer", true),
    ("notes", "string", true),
    ("genres", "array", true),
];
const UPDATE_FIELDS: &[(&str, &str, bool)] = &[
    ("entry_id", "string", false),
    ("status", "string", true),
    ("rating", "number", true),
    ("current_progress", "number", true),
    ("notes", "string", true),
    ("genres", "array", true),
];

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
            .map(|&(field, kind, nullable)| {
                let schema = if kind == "array" {
                    json!({"type": kind, "items": {"type": "string"}})
                } else {
                    json!({"type": kind})
                };
                (
                    field.to_owned(),
                    if nullable {
                        json!({"anyOf": [schema, {"type": "null"}]})
                    } else {
                        schema
                    },
                )
            })
            .collect::<Map<_, _>>();
        let required = fields.iter().map(|(field, _, _)| field).collect::<Vec<_>>();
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
            Ok(title) => format!("Entrada '{title}' creada correctamente."),
            Err(error) => format!("No se pudo crear la entrada: {error}"),
        },
        _ => match update(db, user, args).await {
            Ok(title) => format!("Entrada '{title}' actualizada correctamente."),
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
        let value = call
            .input
            .get(field)
            .ok_or("Field required")
            .and_then(|value| match kind {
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
                "{} [{}] — {} — entry_id: {}",
                entry.title,
                entry.r#type.as_str(),
                entry.status.as_str(),
                entry.id
            )
        })
        .collect::<Vec<_>>()
        .join("\n"))
}

async fn create(db: &PgPool, user: Uuid, args: &Value) -> Result<String, String> {
    let kind = args["type"].as_str().ok_or("Falta type")?;
    let status = args["status"].as_str().ok_or("Falta status")?;
    EntryType::parse(kind).ok_or_else(|| format!("{} is not a valid EntryType", repr(kind)))?;
    EntryStatus::parse(status)
        .ok_or_else(|| format!("{} is not a valid EntryStatus", repr(status)))?;
    let mut fields = HashMap::new();
    for key in ["title", "type", "status", "rating", "year", "notes"] {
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
    let mut tx = db
        .begin()
        .await
        .map_err(ApiError::from)
        .map_err(error_text)?;
    // El repositorio Python no escribe genres en el alta y la tool no enriquece.
    let entry = collection_service::create_owned(&mut tx, user, data)
        .await
        .map_err(error_text)?;
    tx.commit()
        .await
        .map_err(ApiError::from)
        .map_err(error_text)?;
    Ok(entry.title)
}

async fn update(db: &PgPool, user: Uuid, mut args: Value) -> Result<String, String> {
    let raw = args["entry_id"].take();
    let id = Uuid::parse_str(raw.as_str().ok_or("badly formed hexadecimal UUID string")?)
        .map_err(|_| "badly formed hexadecimal UUID string")?;
    if let Some(status) = args["status"].as_str().filter(|status| !status.is_empty()) {
        EntryStatus::parse(status)
            .ok_or_else(|| format!("{} is not a valid EntryStatus", repr(status)))?;
    } else {
        args["status"] = Value::Null;
    }
    let update = EntryUpdate::parse(args).map_err(error_text)?;
    let mut tx = db
        .begin()
        .await
        .map_err(ApiError::from)
        .map_err(error_text)?;
    let entry = collection_service::update_owned(&mut tx, user, id, update)
        .await
        .map_err(error_text)?;
    tx.commit()
        .await
        .map_err(ApiError::from)
        .map_err(error_text)?;
    Ok(entry.title)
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
