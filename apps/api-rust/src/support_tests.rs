//! Apoyo común de las pruebas que necesitan PostgreSQL o un proveedor falso.

use std::{
    collections::HashMap,
    env,
    sync::{Arc, Mutex},
};

use aws_sdk_bedrockruntime::config::{BehaviorVersion, Credentials, Region, retry::RetryConfig};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, Uri},
    response::IntoResponse,
    routing::post,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    external_search::{CatalogSettings, ExternalSearchService},
    llm::JsonLlm,
};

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

/// Trakt falso: responde lo que se le ponga en cada ruta y 404 en las demás.
#[derive(Clone)]
pub(crate) struct FakeTrakt {
    pub(crate) url: String,
    pages: Arc<Mutex<HashMap<String, Value>>>,
    /// Rutas pedidas, en orden.
    pub(crate) asked: Arc<Mutex<Vec<String>>>,
    pub(crate) down: Arc<Mutex<bool>>,
}

impl FakeTrakt {
    pub(crate) async fn start() -> Self {
        let mut fake = Self {
            url: String::new(),
            pages: Arc::default(),
            asked: Arc::default(),
            down: Arc::default(),
        };
        let state = fake.clone();
        fake.url = serve(Router::new().fallback(move |headers: HeaderMap, uri: Uri| {
            let state = state.clone();
            async move {
                assert_eq!(headers["trakt-api-key"], "prueba");
                assert_eq!(headers["trakt-api-version"], "2");
                state.asked.lock().unwrap().push(uri.path().into());
                if *state.down.lock().unwrap() {
                    return StatusCode::BAD_GATEWAY.into_response();
                }
                match state.pages.lock().unwrap().get(uri.path()) {
                    Some(page) => Json(page.clone()).into_response(),
                    None => StatusCode::NOT_FOUND.into_response(),
                }
            }
        }))
        .await;
        fake
    }

    pub(crate) fn set(&self, path: &str, page: Value) {
        self.pages.lock().unwrap().insert(path.into(), page);
    }

    /// Ficha de una película o serie, con lo justo.
    pub(crate) fn item(id: &str, title: &str, year: i32, status: &str) -> Value {
        json!({
            "title": title, "year": year, "status": status, "overview": "In English.",
            "ids": {"trakt": id.parse::<u64>().unwrap(), "slug": format!("obra-{id}")},
            "available_translations": ["en"], "genres": ["science-fiction"],
            "images": {"poster": ["media.trakt.tv/p.webp"]},
        })
    }

    pub(crate) fn movie(&self, id: &str, title: &str, year: i32) {
        self.set(
            &format!("/movies/{id}"),
            Self::item(id, title, year, "released"),
        );
    }

    /// Cada temporada es (episodios emitidos, episodios anunciados).
    pub(crate) fn show(&self, id: &str, title: &str, status: &str, seasons: &[(u64, u64)]) {
        self.set(&format!("/shows/{id}"), Self::item(id, title, 2010, status));
        let season = |(index, &(aired, total)): (usize, &(u64, u64))| {
            let episodes: Vec<_> = (1..=total)
                .map(|number| {
                    let year = if number <= aired { 2011 } else { 2099 };
                    json!({"number": number, "first_aired": format!("{year}-01-01T20:00:00.000Z")})
                })
                .collect();
            json!({"number": index + 1, "episode_count": total, "aired_episodes": aired,
                   "episodes": episodes})
        };
        // Los especiales van en la temporada 0 y no cuentan.
        let specials = json!({"number": 0, "episode_count": 5, "aired_episodes": 5});
        let seasons = std::iter::once(specials).chain(seasons.iter().enumerate().map(season));
        self.set(&format!("/shows/{id}/seasons"), seasons.collect());
    }

    /// Servicio nuevo cada vez: así no arrastra la pausa de un minuto tras un fallo.
    pub(crate) fn catalog(&self) -> ExternalSearchService {
        ExternalSearchService::new(CatalogSettings {
            trakt_url: self.url.clone(),
            trakt_client_id: "prueba".into(),
            image_secret: "secreto".into(),
            ..CatalogSettings::default()
        })
    }
}

/// La base se comparte entre pruebas: cada una usa una obra distinta.
pub(crate) fn new_work_id() -> String {
    (Uuid::new_v4().as_u128() % 2_000_000_000).to_string()
}
