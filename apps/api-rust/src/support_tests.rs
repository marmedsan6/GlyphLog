//! Apoyo común de las pruebas que necesitan PostgreSQL o un proveedor falso.

use std::{env, sync::Arc};

use aws_sdk_bedrockruntime::config::{BehaviorVersion, Credentials, Region, retry::RetryConfig};
use axum::{Json, Router, extract::State, routing::post};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::llm::JsonLlm;

/// El presupuesto de GlyphAI es global en la base de datos: las pruebas que lo agotan y las
/// que llegan a un modelo no pueden solaparse.
pub(crate) static SPEND: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) async fn database() -> PgPool {
    PgPool::connect(&env::var("GLYPHLOG_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap()
}

/// Usuario nuevo por prueba: la base de datos se comparte y nunca se vacía.
pub(crate) async fn new_user(db: &PgPool) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO users (id, email) VALUES ($1, $2)")
        .bind(id)
        .bind(format!("{id}@example.com"))
        .execute(db)
        .await
        .unwrap();
    id
}

pub(crate) async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

type Reply = Arc<dyn Fn(&str) -> String + Send + Sync>;

/// Bedrock falso para las llamadas sin streaming: `reply` recibe el prompt y devuelve el
/// texto que escribiría el modelo.
pub(crate) async fn fake_llm(reply: impl Fn(&str) -> String + Send + Sync + 'static) -> JsonLlm {
    let reply: Reply = Arc::new(reply);
    let app = Router::new()
        .route(
            "/model/{model}/invoke",
            post(|State(reply): State<Reply>, body: String| async move {
                let body: Value = serde_json::from_str(&body).unwrap();
                let prompt = body["messages"][0]["content"].as_str().unwrap().to_owned();
                Json(json!({
                    "usage": {"input_tokens": 1, "output_tokens": 1},
                    "content": [{"type": "text", "text": reply(&prompt)}],
                }))
            }),
        )
        .with_state(reply);
    let config = aws_sdk_bedrockruntime::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .credentials_provider(Credentials::new("fixture", "fixture", None, None, "test"))
        .endpoint_url(serve(app).await)
        .retry_config(RetryConfig::disabled())
        .build();
    JsonLlm::bedrock(
        aws_sdk_bedrockruntime::Client::from_conf(config),
        "us.fixture:0".into(),
    )
}
