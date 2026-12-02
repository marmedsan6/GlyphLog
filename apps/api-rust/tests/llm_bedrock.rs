//! El SDK firma y reintenta contra un endpoint HTTP local con credenciales sintéticas.

#![forbid(unsafe_code)]

use std::{sync::Arc, time::Duration};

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
use glyphlog_api_rust::llm::{JsonLlm, LlmError};
use serde_json::{Value, json};
use tokio::{net::TcpListener, sync::Mutex};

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
        "rejected" => (
            StatusCode::FORBIDDEN,
            Json(json!({"__type": "AccessDeniedException", "message": "fixture"})),
        ),
        "timeout" => {
            tokio::time::sleep(Duration::from_secs(2)).await;
            (StatusCode::OK, Json(json!({})))
        }
        "invalid JSON" => (StatusCode::OK, Json(json!({"content": [{"text": "["}]}))),
        _ => (
            StatusCode::OK,
            Json(json!({"content": [
                {"text": "```json\n[1,2]\n```"},
                {"text": "este bloque no se lee"}
            ]})),
        ),
    }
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
            .invoke_json("retry", 0.3, Some("sistema"))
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
async fn returns_errors_for_rejection_timeout_and_invalid_json() {
    let (client, fixture) = client(3).await;
    for (prompt, attempts) in [("rejected", 1), ("timeout", 3), ("invalid JSON", 1)] {
        let error = client.invoke_json(prompt, 0.3, None).await.unwrap_err();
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
