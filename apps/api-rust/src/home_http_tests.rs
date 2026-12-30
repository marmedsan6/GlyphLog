//! Rutas personales de la portada con el router completo, sin PostgreSQL ni red.
//!
//! Lo que necesita una sesión real (token válido, 200 con `Cache-Control: private, no-store`
//! y datos del usuario) se comprueba contra el stack (CA-35, CA-42).

use serde_json::{Value, json};

use super::discover_tests::{api, get};
use super::*;
use crate::discover_fixtures::{FakeOrigin, Reply};

#[tokio::test]
async fn home_routes_without_bearer_are_401_before_touching_database_or_anilist() {
    let origin = FakeOrigin::start(Reply::Status(500, None)).await;
    let api = api(&origin, "client-id").await;
    for path in ["me", "for-you"] {
        for authorization in [None, Some("Basic abc")] {
            let response = get(&format!("{api}/api/v1/home/{path}"), authorization).await;
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "{path}");
            assert_eq!(
                response.json::<Value>().await.unwrap(),
                json!({"detail": "Not authenticated"})
            );
        }
    }
    assert_eq!(origin.count(), 0);
}

#[tokio::test]
async fn private_json_is_never_stored() {
    let turn = collection_turn::read().await.unwrap();
    let response = private_json(&json!({"continuing": []}), turn).unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CACHE_CONTROL],
        "private, no-store"
    );
}
