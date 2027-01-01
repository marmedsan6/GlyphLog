//! Bedrock falso para el chat: responde con el mismo formato binario de eventos que AWS.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use aws_sdk_bedrockruntime::config::{BehaviorVersion, Credentials, Region, retry::RetryConfig};
use axum::{Json, Router, extract::State, http::header, routing::post};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

use super::ChatBedrock;
use crate::support_tests::serve;

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |mut crc, &byte| {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
        crc
    })
}

fn event(frame: &Value) -> Vec<u8> {
    let mut headers = Vec::new();
    for (name, value) in [
        (":message-type", "event"),
        (":event-type", "chunk"),
        (":content-type", "application/json"),
    ] {
        headers.push(name.len() as u8);
        headers.extend_from_slice(name.as_bytes());
        headers.push(7);
        headers.extend_from_slice(&(value.len() as u16).to_be_bytes());
        headers.extend_from_slice(value.as_bytes());
    }
    let payload = json!({"bytes": STANDARD.encode(frame.to_string())}).to_string();
    let mut message = Vec::new();
    message.extend_from_slice(&((16 + headers.len() + payload.len()) as u32).to_be_bytes());
    message.extend_from_slice(&(headers.len() as u32).to_be_bytes());
    message.extend_from_slice(&crc32(&message).to_be_bytes());
    message.extend_from_slice(&headers);
    message.extend_from_slice(payload.as_bytes());
    message.extend_from_slice(&crc32(&message).to_be_bytes());
    message
}

/// Un turno del modelo que solo escribe texto.
pub(crate) fn says(parts: &[&str]) -> Vec<Value> {
    parts
        .iter()
        .map(|text| {
            json!({"type": "content_block_delta", "index": 0,
                   "delta": {"type": "text_delta", "text": text}})
        })
        .collect()
}

/// Un turno del modelo que pide una herramienta.
pub(crate) fn uses(name: &str, input: Value) -> Vec<Value> {
    vec![
        json!({"type": "content_block_start", "index": 0,
               "content_block": {"type": "tool_use", "id": "t1", "name": name}}),
        json!({"type": "content_block_delta", "index": 0,
               "delta": {"type": "input_json_delta", "partial_json": input.to_string()}}),
    ]
}

#[derive(Clone, Default)]
pub(crate) struct Model {
    turns: Arc<Mutex<VecDeque<Vec<Value>>>>,
    pub(crate) requests: Arc<Mutex<Vec<Value>>>,
}

/// Un rechazo de AWS por exceso de peticiones.
pub(crate) fn saturated() -> Vec<Value> {
    vec![json!({"status": 429})]
}

/// Cliente que responde con `turns` en orden. Sin turnos restantes devuelve un error.
pub(crate) async fn scripted(turns: Vec<Vec<Value>>) -> (ChatBedrock, Model) {
    let model = Model::default();
    model.turns.lock().unwrap().extend(turns);
    let app = Router::new()
        .route(
            "/model/{model}/invoke-with-response-stream",
            post(
                |State(model): State<Model>, Json(request): Json<Value>| async move {
                    model.requests.lock().unwrap().push(request);
                    let turn = model.turns.lock().unwrap().pop_front();
                    let status = match &turn {
                        Some(frames) => frames
                            .first()
                            .and_then(|frame| frame["status"].as_u64())
                            .unwrap_or(200),
                        None => 400,
                    };
                    let body: Vec<u8> = turn.iter().flatten().flat_map(event).collect();
                    (
                        axum::http::StatusCode::from_u16(status as u16).unwrap(),
                        [(header::CONTENT_TYPE, "application/vnd.amazon.eventstream")],
                        body,
                    )
                },
            ),
        )
        .with_state(model.clone());
    let config = aws_sdk_bedrockruntime::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .credentials_provider(Credentials::new("fixture", "fixture", None, None, "test"))
        .endpoint_url(serve(app).await)
        .retry_config(RetryConfig::disabled())
        .build();
    let client = ChatBedrock {
        client: aws_sdk_bedrockruntime::Client::from_conf(config),
        model: "us.fixture:0".into(),
        read_timeout: Duration::from_secs(5),
        saturated_wait: Duration::from_millis(1),
    };
    (client, model)
}
