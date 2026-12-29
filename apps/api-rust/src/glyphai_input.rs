//! Validación de entrada compatible con los esquemas de GlyphAI en FastAPI.

use std::collections::HashMap;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    account_input::{body_object, device_uuid},
    collection::query_integer,
    error::ApiError,
    import_input::python_trim,
};

/// Suma de todos los mensajes: el historial entero se reenvía al modelo en cada llamada.
const MAX_CONVERSATION_CHARS: usize = 100_000;

#[derive(utoipa::ToSchema)]
pub(crate) struct ChatRequest {
    #[schema(min_items = 1, max_items = 50)]
    pub(crate) messages: Vec<ChatMessage>,
    pub(crate) conversation_id: Option<Uuid>,
}

#[derive(utoipa::ToSchema)]
pub(crate) struct ChatMessage {
    #[schema(rename = "role", value_type = crate::openapi::ChatRole)]
    pub(crate) user: bool,
    #[schema(min_length = 1, max_length = 100000, pattern = r"\S")]
    pub(crate) content: String,
}

impl ChatRequest {
    pub(crate) fn parse(body: &Value) -> Result<Self, ApiError> {
        let body = body_object(body)?;
        let messages = body
            .get("messages")
            .ok_or_else(|| invalid("Field required"))
            .and_then(parse_messages);
        let (messages, conversation_id) =
            combine(messages, conversation_id(body.get("conversation_id")))?;
        Ok(Self {
            messages,
            conversation_id,
        })
    }

    pub(crate) fn history(&self) -> Vec<Value> {
        let mut history: Vec<Value> = Vec::new();
        for (index, message) in self.messages.iter().enumerate() {
            let role = if message.user { "user" } else { "assistant" };
            let content = if !message.user && index + 1 == self.messages.len() {
                // LangChain solo quita el whitespace final del último turno de asistente.
                message.content.trim_end_matches(python_whitespace)
            } else {
                &message.content
            };
            if message.user
                && let Some(previous) = history.last_mut().filter(|last| last["role"] == "user")
            {
                let block = json!({"type": "text", "text": content});
                match &mut previous["content"] {
                    Value::Array(blocks) => blocks.push(block),
                    first => {
                        *first = json!([{"type": "text", "text": first.take()}, block]);
                    }
                }
            } else {
                let content = if message.user {
                    json!(content)
                } else if content.is_empty() {
                    json!([])
                } else {
                    json!([{"type": "text", "text": content}])
                };
                history.push(json!({"role": role, "content": content}));
            }
        }
        history
    }
}

fn python_whitespace(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\u{1c}'..='\u{1f}')
}

fn parse_messages(value: &Value) -> Result<Vec<ChatMessage>, ApiError> {
    let items = value
        .as_array()
        .ok_or_else(|| invalid("Input should be a valid list"))?;
    if items.len() > 50 {
        return Err(invalid(format!(
            "List should have at most 50 items after validation, not {}",
            items.len()
        )));
    }
    if items.is_empty() {
        return Err(invalid(
            "List should have at least 1 item after validation, not 0",
        ));
    }
    let mut errors = Vec::new();
    let mut messages = Vec::with_capacity(items.len());
    for item in items {
        match parse_message(item) {
            Ok(message) => messages.push(message),
            Err(ApiError::Invalid(detail)) => errors.push(detail),
            Err(error) => return Err(error),
        }
    }
    if !errors.is_empty() {
        return Err(invalid(errors.join("; ")));
    }
    let size = messages
        .iter()
        .map(|message| message.content.chars().count())
        .sum::<usize>();
    if size > MAX_CONVERSATION_CHARS {
        return Err(invalid(format!(
            "La conversación es demasiado larga: tiene {size} caracteres y el máximo es {MAX_CONVERSATION_CHARS}. Empieza una nueva."
        )));
    }
    Ok(messages)
}

fn parse_message(item: &Value) -> Result<ChatMessage, ApiError> {
    let item = item
        .as_object()
        .ok_or_else(|| invalid("Input should be a valid dictionary or instance of ChatMessage"))?;
    let role = match item.get("role") {
        Some(Value::String(role)) if role == "user" => Ok(true),
        Some(Value::String(role)) if role == "assistant" || role == "system" => Ok(false),
        None => Err(invalid("Field required")),
        _ => Err(invalid("Input should be 'user', 'assistant' or 'system'")),
    };
    let content = item
        .get("content")
        .ok_or_else(|| invalid("Field required"))
        .and_then(|value| {
            let text = value
                .as_str()
                .ok_or_else(|| invalid("Input should be a valid string"))?;
            if text.is_empty() {
                return Err(invalid("String should have at least 1 character"));
            }
            if text.chars().count() > 100_000 {
                return Err(invalid("String should have at most 100000 characters"));
            }
            if python_trim(text).is_empty() {
                return Err(invalid("Value error, El mensaje no puede estar vacío"));
            }
            Ok(text.to_owned())
        });
    let (user, content) = combine(role, content)?;
    Ok(ChatMessage { user, content })
}

pub(crate) fn conversation_id(input: Option<&Value>) -> Result<Option<Uuid>, ApiError> {
    match input {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(id)) => device_uuid(id).map(Some),
        Some(_) => Err(invalid(
            "UUID input should be a string, bytes or UUID object",
        )),
    }
}

pub(crate) fn pagination(params: &HashMap<String, String>) -> Result<(i64, i64), ApiError> {
    let parse = |key, default| {
        query_integer(params, key, default)
            .map_err(invalid)
            .and_then(|number| {
                if number < 1 {
                    Err(invalid("Input should be greater than or equal to 1"))
                } else {
                    Ok(number)
                }
            })
    };
    combine(
        parse("page", 1),
        parse("limit", 15).and_then(|limit| {
            if limit > 50 {
                Err(invalid("Input should be less than or equal to 50"))
            } else {
                Ok(limit)
            }
        }),
    )
}

pub(crate) fn combine<T, U>(
    left: Result<T, ApiError>,
    right: Result<U, ApiError>,
) -> Result<(T, U), ApiError> {
    match (left, right) {
        (Ok(left), Ok(right)) => Ok((left, right)),
        (Err(ApiError::Invalid(left)), Err(ApiError::Invalid(right))) => {
            Err(invalid(format!("{left}; {right}")))
        }
        (Err(error), _) | (_, Err(error)) => Err(error),
    }
}

fn invalid(detail: impl Into<String>) -> ApiError {
    ApiError::Invalid(detail.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conversation(sizes: &[usize]) -> Value {
        let messages = sizes
            .iter()
            .map(|&size| json!({"role": "user", "content": "ñ".repeat(size)}))
            .collect::<Vec<_>>();
        json!({"messages": messages})
    }

    #[test]
    fn limits_the_whole_conversation_not_only_each_message() {
        assert!(ChatRequest::parse(&conversation(&[50_000, 50_000])).is_ok());
        let Err(ApiError::Invalid(detail)) =
            ChatRequest::parse(&conversation(&[50_000, 50_000, 1]))
        else {
            panic!("debe rechazar la conversación");
        };
        assert_eq!(
            detail,
            "La conversación es demasiado larga: tiene 100001 caracteres y el máximo es 100000. Empieza una nueva."
        );
    }
}
