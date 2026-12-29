//! Rutas públicas de descubrimiento probadas con el router completo, sin PostgreSQL ni red.

use std::sync::Arc;

use chrono::Utc;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use sqlx::postgres::PgPoolOptions;

use super::*;
use crate::{
    discover_cache::{CachePolicy, Clock},
    discover_fixtures::{FakeOrigin, Reply, anime, anime_page},
    discover_service::DiscoverConfig,
};

const KEY: &str = "glyphlog-testing-only-secret-no-production";

/// Servidor con la API completa. El pool apunta a un puerto cerrado: cualquier consulta a la
/// base de datos haría fallar la petición.
pub(super) async fn api(origin: &FakeOrigin, igdb_client_id: &str) -> String {
    let pool = PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_secs(1))
        .connect_lazy("postgresql://glyphlog@127.0.0.1:9/glyphlog")
        .unwrap();
    let clock: Clock = Arc::new(|| "2026-12-17T10:00:00Z".parse().unwrap());
    let config = DiscoverConfig {
        anilist_url: origin.url.clone(),
        igdb_base_url: origin.url.clone(),
        twitch_token_url: format!("{}/token", origin.url),
        igdb_client_id: igdb_client_id.into(),
        igdb_client_secret: "secret".into(),
        policy: CachePolicy::default(),
    };
    let app = router_with_discover(
        pool,
        JwtVerifier::new(KEY, Algorithm::HS256),
        vec![HeaderValue::from_static("http://localhost:5173")],
        AccountService::new(KEY, Algorithm::HS256, crate::AccountConfig::default()),
        crate::session_service::SessionService::new(
            crate::session_service::SessionConfig::default(),
        ),
        Arc::new(DiscoverService::new(config, clock)),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

fn valid_token() -> String {
    let claims = json!({"sub": Uuid::nil(), "exp": Utc::now().timestamp() + 600});
    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(KEY.as_bytes()),
    )
    .unwrap()
}

pub(super) async fn get(url: &str, authorization: Option<&str>) -> reqwest::Response {
    let request = reqwest::Client::new().get(url);
    let request = match authorization {
        Some(value) => request.header(header::AUTHORIZATION, value),
        None => request,
    };
    request.send().await.unwrap()
}

#[tokio::test]
async fn public_responses_ignore_authorization_and_are_publicly_cacheable() {
    let page = anime_page(
        1,
        vec![anime(1, "Frieren", 900, Some(82), &["Drama"])],
        Some(vec![]),
    );
    let origin = FakeOrigin::start(Reply::Json(page)).await;
    let api = api(&origin, "client-id").await;
    let bearer = format!("Bearer {}", valid_token());
    let url = format!("{api}/api/v1/discover/anime-season?period=current");
    let mut bodies = Vec::new();
    for authorization in [None, Some(bearer.as_str()), Some("Bearer basura")] {
        let response = get(&url, authorization).await;
        assert_eq!(response.status(), StatusCode::OK, "{authorization:?}");
        assert_eq!(
            response.headers()[header::CACHE_CONTROL],
            "public, max-age=300"
        );
        bodies.push(response.bytes().await.unwrap());
    }
    assert!(bodies.iter().all(|body| *body == bodies[0]));
    let body: Value = serde_json::from_slice(&bodies[0]).unwrap();
    assert_eq!(body["items"][0]["title"], "Frieren");
    assert_eq!(origin.count(), 1);

    // Control: una ruta que sí consulta la base de datos falla con este pool.
    let stats = get(&format!("{api}/api/v1/stats/overview"), Some(&bearer)).await;
    assert_eq!(stats.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn manga_and_games_are_public_too() {
    let origin = FakeOrigin::start(Reply::Json(json!({"data": {"Page": {"media": []}}}))).await;
    let api = api(&origin, "client-id").await;
    let response = get(
        &format!("{api}/api/v1/discover/manga"),
        Some("Bearer basura"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CACHE_CONTROL],
        "public, max-age=300"
    );
    let body: Value = response.json().await.unwrap();
    assert_eq!(
        (body["list"].clone(), body["items"].clone()),
        (json!("trending"), json!([]))
    );

    origin.set(Reply::Json(json!([])));
    let response = get(
        &format!("{api}/api/v1/discover/games?window=quarter"),
        Some("Bearer basura"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CACHE_CONTROL],
        "public, max-age=300"
    );
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["window"], "quarter");
    assert_eq!(body["from"], "2027-01-01");
}

#[tokio::test]
async fn invalid_parameters_return_422_with_the_expected_detail() {
    let origin = FakeOrigin::start(Reply::Status(500, None)).await;
    let api = api(&origin, "client-id").await;
    for (path, detail) in [
        (
            "anime-season?period=otra",
            "Input should be 'current' or 'next'",
        ),
        ("manga?list=otra", "Input should be 'trending' or 'new'"),
        ("games?window=otra", "Input should be 'month' or 'quarter'"),
    ] {
        let response = get(&format!("{api}/api/v1/discover/{path}"), None).await;
        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{path}"
        );
        assert_eq!(
            response.json::<Value>().await.unwrap(),
            json!({"detail": detail})
        );
    }
    assert_eq!(origin.count(), 0);
}

#[tokio::test]
async fn unavailable_sources_return_503_with_the_endpoint_detail_and_no_public_cache() {
    let origin = FakeOrigin::start(Reply::Status(500, None)).await;
    let api = api(&origin, "client-id").await;
    for (path, detail) in [
        (
            "anime-season?period=next",
            "No se pudo cargar la temporada de AniList. Inténtalo más tarde.",
        ),
        (
            "manga?list=new",
            "No se pudo cargar el manga de AniList. Inténtalo más tarde.",
        ),
        (
            "games?window=month",
            "No se pudieron cargar los juegos de IGDB. Inténtalo más tarde.",
        ),
    ] {
        let response = get(&format!("{api}/api/v1/discover/{path}"), None).await;
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE, "{path}");
        assert!(response.headers().get(header::CACHE_CONTROL).is_none());
        assert_eq!(
            response.json::<Value>().await.unwrap(),
            json!({"detail": detail})
        );
    }
}

#[tokio::test]
async fn games_without_igdb_credentials_return_503_without_network() {
    let origin = FakeOrigin::start(Reply::Json(json!([]))).await;
    let api = api(&origin, "").await;
    let response = get(&format!("{api}/api/v1/discover/games"), None).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        response.json::<Value>().await.unwrap(),
        json!({"detail": "El catálogo de juegos no está configurado"})
    );
    assert_eq!(origin.count(), 0);
}
