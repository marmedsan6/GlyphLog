//! El SDK firma y reintenta contra un endpoint HTTP local con credenciales sintéticas.

#![forbid(unsafe_code)]

use std::{sync::Arc, time::Duration};

use crate::llm::{JsonLlm, LlmError, unbilled};
use aws_sdk_bedrockruntime::config::{
    BehaviorVersion, Credentials, Region, retry::RetryConfig, timeout::TimeoutConfig,
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::post,
};
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::Mutex};
use uuid::Uuid;

#[derive(Clone, Default)]
struct Fixture(Arc<Mutex<Vec<Value>>>);

async fn invoke(
    State(fixture): State<Fixture>,
    Path(model): Path<String>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    assert_eq!(model, "us.fixture:0");
    assert!(
        headers["authorization"]
            .to_str()
            .unwrap()
            .starts_with("AWS4-HMAC-SHA256 Credential=fixture/")
    );
    let body: Value = serde_json::from_str(&body).unwrap();
    let prompt = body["messages"][0]["content"].as_str().unwrap().to_owned();
    let hits = {
        let mut requests = fixture.0.lock().await;
        requests.push(body);
        requests.len()
    };
    match prompt.as_str() {
        "retry" if hits <= 2 => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"message": "fixture"})),
        ),
        "saturated" if hits <= 2 => (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({"__type": "ThrottlingException", "message": "fixture"})),
        ),
        "rejected" => (
            StatusCode::FORBIDDEN,
            Json(json!({"__type": "AccessDeniedException", "message": "fixture"})),
        ),
        "timeout" => {
            tokio::time::sleep(Duration::from_secs(2)).await;
            (StatusCode::OK, Json(json!({})))
        }
        "invalid JSON" => (
            StatusCode::OK,
            Json(json!({"usage":{"input_tokens":11,"output_tokens":4},"content": [{"text": "["}]})),
        ),
        _ => (
            StatusCode::OK,
            Json(json!({"content": [
                {"text": "```json\n[1,2]\n```"},
                {"text": "este bloque no se lee"}
            ]})),
        ),
    }
}

pub(crate) async fn local_clients() -> [JsonLlm; 2] {
    let (bedrock, _) = client(1).await;
    let app = Router::new().route(
        "/chat/completions",
        post(|| async {
            Json(json!({
                "usage": {"prompt_tokens": 12, "completion_tokens": 5},
                "choices": [{"message": {"content": "["}}]
            }))
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let openai = JsonLlm::open_ai(
        Uuid::new_v4().to_string(),
        &endpoint,
        "local".into(),
        Duration::from_secs(2),
    )
    .unwrap();
    [bedrock, openai]
}

async fn client(max_attempts: u32) -> (JsonLlm, Fixture) {
    let fixture = Fixture::default();
    let app = Router::new()
        .route("/model/{model}/invoke", post(invoke))
        .with_state(fixture.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let config = aws_sdk_bedrockruntime::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .credentials_provider(Credentials::new("fixture", "fixture", None, None, "test"))
        .endpoint_url(endpoint)
        .retry_config(
            RetryConfig::standard()
                .with_max_attempts(max_attempts)
                .with_initial_backoff(Duration::from_millis(1)),
        )
        .timeout_config(
            TimeoutConfig::builder()
                .connect_timeout(Duration::from_secs(1))
                .read_timeout(Duration::from_millis(200))
                .build(),
        )
        .build();
    let sdk = aws_sdk_bedrockruntime::Client::from_conf(config);
    (JsonLlm::bedrock(sdk, "us.fixture:0".into()), fixture)
}

#[tokio::test]
async fn signs_invoke_model_and_retries_with_the_same_body() {
    let (client, fixture) = client(3).await;
    assert_eq!(
        client
            .invoke_inner(None, "retry", 0.3, Some("sistema"))
            .await
            .unwrap(),
        json!([1, 2]),
    );
    let expected = json!({
        "anthropic_version": "bedrock-2023-05-31",
        "max_tokens": 4096,
        "temperature": 0.3,
        "system": "sistema",
        "messages": [{"role": "user", "content": "retry"}],
    });
    assert_eq!(*fixture.0.lock().await, vec![expected; 3]);
}

#[tokio::test]
async fn retries_saturation_without_the_sdk() {
    let (client, fixture) = client(1).await;
    assert_eq!(
        client
            .invoke_inner(None, "saturated", 0.3, None)
            .await
            .unwrap(),
        json!([1, 2]),
    );
    assert_eq!(fixture.0.lock().await.len(), 3);
}

#[test]
fn only_rejections_before_the_model_are_unbilled() {
    for status in [400, 403, 429, 503] {
        assert!(unbilled(Some(status)), "{status}");
    }
    for status in [Some(408), Some(424), Some(500), None] {
        assert!(!unbilled(status), "{status:?}");
    }
}

#[tokio::test]
async fn returns_errors_for_rejection_timeout_and_invalid_json() {
    let (client, fixture) = client(3).await;
    for (prompt, attempts) in [("rejected", 1), ("timeout", 3), ("invalid JSON", 1)] {
        let error = client
            .invoke_inner(None, prompt, 0.3, None)
            .await
            .unwrap_err();
        match prompt {
            "rejected" => assert!(
                matches!(error, LlmError::BedrockService(code) if code == "AccessDeniedException")
            ),
            "timeout" => assert!(matches!(error, LlmError::BedrockTransport)),
            _ => assert!(matches!(error, LlmError::InvalidJson(_))),
        }
        let mut requests = fixture.0.lock().await;
        assert_eq!(requests.len(), attempts, "{prompt}");
        assert!(requests.iter().all(|body| body.get("system").is_none()));
        requests.clear();
    }
}
