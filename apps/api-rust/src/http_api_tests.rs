//! Reglas de la API probadas con el router completo y PostgreSQL migrado: sesión, permisos y
//! aislamiento entre usuarios. Los submódulos cubren colección, cuenta y GlyphAI.

use std::time::Instant;

use axum::{Json, Router, http::HeaderValue, routing::get};
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::Utc;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use reqwest::{Method, RequestBuilder, StatusCode};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    AccountConfig, router_with_account_config,
    support_tests::{database, new_user, serve},
};

#[path = "http_entries_tests.rs"]
mod entries;

#[path = "http_details_tests.rs"]
mod details;

#[path = "http_screen_tests.rs"]
mod screen;

#[path = "http_lists_tests.rs"]
mod lists;

#[path = "http_account_tests.rs"]
mod account;

#[path = "http_credentials_tests.rs"]
mod credentials;

#[path = "http_ai_tests.rs"]
mod ai;

#[path = "http_feedback_tests.rs"]
mod feedback;

#[path = "http_community_tests.rs"]
mod community;

#[path = "http_forum_tests.rs"]
mod forum;

#[path = "http_session_tests.rs"]
mod sessions;

const KEY: &str = "glyphlog-testing-only-secret-no-production";

struct Api {
    url: String,
    db: PgPool,
    client: reqwest::Client,
}

struct Session {
    id: Uuid,
    token: String,
}

fn token_for(id: Uuid) -> String {
    let claims = json!({"sub": id, "exp": Utc::now().timestamp() + 600});
    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(KEY.as_bytes()),
    )
    .unwrap()
}

/// Sin límites de ritmo que estorben: las cuotas tienen su propia prueba.
fn unlimited() -> AccountConfig {
    AccountConfig {
        rate_limit_register: "1000/minute".into(),
        rate_limit_login: "1000/minute".into(),
        ..AccountConfig::default()
    }
}

impl Api {
    async fn start() -> Self {
        Self::with(unlimited()).await
    }

    async fn with(account: AccountConfig) -> Self {
        Self::with_origins(account, vec![]).await
    }

    /// Igual que `with`, pero declarando orígenes permitidos.
    async fn with_origins(account: AccountConfig, origins: Vec<HeaderValue>) -> Self {
        let db = database().await;
        let app = router_with_account_config(db.clone(), KEY, Algorithm::HS256, origins, account);
        Self {
            url: serve(app).await,
            db,
            client: reqwest::Client::new(),
        }
    }

    /// Usuario creado directamente, sin pasar por el registro ni por bcrypt.
    async fn session(&self) -> Session {
        let id = new_user(&self.db).await;
        Session {
            id,
            token: token_for(id),
        }
    }

    fn request(&self, method: Method, path: &str, token: &str) -> RequestBuilder {
        let request = self.client.request(method, format!("{}{path}", self.url));
        if token.is_empty() {
            request
        } else {
            request.bearer_auth(token)
        }
    }

    async fn get(&self, path: &str, token: &str) -> (StatusCode, Value) {
        send(self.request(Method::GET, path, token)).await
    }

    async fn delete(&self, path: &str, token: &str) -> (StatusCode, Value) {
        send(self.request(Method::DELETE, path, token)).await
    }

    async fn post(&self, path: &str, token: &str, body: Value) -> (StatusCode, Value) {
        send(self.request(Method::POST, path, token).json(&body)).await
    }

    async fn put(&self, path: &str, token: &str, body: Value) -> (StatusCode, Value) {
        send(self.request(Method::PUT, path, token).json(&body)).await
    }

    async fn patch(&self, path: &str, token: &str, body: Value) -> (StatusCode, Value) {
        send(self.request(Method::PATCH, path, token).json(&body)).await
    }

    async fn create(&self, token: &str, fields: &[(&str, &str)]) -> (StatusCode, Value) {
        send(
            self.request(Method::POST, "/api/v1/entries/", token)
                .form(fields),
        )
        .await
    }

    /// Envía un formulario multipart con un archivo, como el navegador.
    async fn upload(
        &self,
        path: &str,
        token: &str,
        fields: &[(&str, &str)],
        file_field: &str,
        content: &[u8],
    ) -> (StatusCode, Value) {
        const BOUNDARY: &str = "glyphlog-prueba";
        let mut body = Vec::new();
        for (name, value) in fields {
            body.extend_from_slice(
                format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
                    .as_bytes(),
            );
        }
        body.extend_from_slice(
            format!("--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{file_field}\"; filename=\"a.png\"\r\nContent-Type: image/png\r\n\r\n")
                .as_bytes(),
        );
        body.extend_from_slice(content);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        send(
            self.request(Method::POST, path, token)
                .header(
                    "content-type",
                    format!("multipart/form-data; boundary={BOUNDARY}"),
                )
                .body(body),
        )
        .await
    }

    /// Los juegos no consultan ningún catálogo externo si IGDB no está configurado.
    async fn game(&self, token: &str, title: &str) -> String {
        let (status, entry) = self
            .create(
                token,
                &[("title", title), ("type", "game"), ("status", "watching")],
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{entry}");
        entry["id"].as_str().unwrap().to_owned()
    }

    /// Token de dispositivo de la extensión, emparejado como lo hace Companion.
    async fn companion(&self, owner: &Session) -> (String, String) {
        let (status, pairing) = self
            .post("/api/v1/devices/pair", &owner.token, json!({}))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{pairing}");
        let (status, device) = self
            .post(
                "/api/v1/devices/activate",
                "",
                json!({"pairing_code": pairing["pairing_code"], "device_name": "Firefox"}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{device}");
        (
            device["device_id"].as_str().unwrap().to_owned(),
            device["device_token"].as_str().unwrap().to_owned(),
        )
    }
}

/// Devuelve el estado y el cuerpo, que es `null` si la respuesta no es JSON.
async fn send(request: RequestBuilder) -> (StatusCode, Value) {
    let response = request.send().await.unwrap();
    let status = response.status();
    let body = response.bytes().await.unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

const SOME_ID: &str = "0b7f6a52-4f0e-4a8e-9a0f-4f6a1a1b2c3d";

/// Todas las rutas que exigen sesión, con la clase de token que admiten. Falta
/// `/devices/unpair`, que deja sin valor el token con el que se prueba: tiene su propio test.
fn protected_routes() -> Vec<(Method, String, Scope)> {
    use Scope::{AnyDevice, Assistant, Web};
    let entry = format!("/api/v1/entries/{SOME_ID}");
    let conversation = format!("/api/v1/ai/conversations/{SOME_ID}");
    let favorite = format!("/api/v1/lists/favorites/entries/{SOME_ID}");
    let route = |method, path: &str, scope| (method, path.to_owned(), scope);
    vec![
        route(Method::GET, "/api/v1/entries/", AnyDevice),
        route(Method::POST, "/api/v1/entries/", AnyDevice),
        route(Method::GET, &entry, AnyDevice),
        route(Method::PUT, &entry, Assistant),
        route(Method::DELETE, &entry, Assistant),
        route(Method::GET, &format!("{entry}/details"), Web),
        route(Method::GET, "/api/v1/integrations/simkl", Web),
        route(Method::PATCH, "/api/v1/integrations/simkl", Web),
        route(Method::DELETE, "/api/v1/integrations/simkl", Web),
        route(Method::POST, "/api/v1/integrations/simkl/authorize", Web),
        route(Method::POST, "/api/v1/integrations/simkl/callback", Web),
        route(Method::POST, "/api/v1/integrations/simkl/preview", Web),
        route(Method::POST, "/api/v1/integrations/simkl/import", Web),
        route(Method::PUT, &format!("{entry}/catalog-link"), Web),
        route(Method::POST, &format!("{entry}/cover"), Web),
        route(Method::POST, &format!("{entry}/progress"), AnyDevice),
        route(Method::POST, &format!("{entry}/progress/reset"), Web),
        route(Method::GET, &format!("{entry}/progress/history"), Web),
        route(Method::GET, &format!("{entry}/lists"), Web),
        route(Method::GET, "/api/v1/lists", Web),
        route(Method::POST, "/api/v1/lists", Web),
        route(Method::GET, "/api/v1/lists/preview", Web),
        route(Method::GET, "/api/v1/lists/genres", Web),
        route(Method::GET, "/api/v1/lists/favorites", Web),
        route(Method::PUT, &format!("/api/v1/lists/{SOME_ID}"), Web),
        route(Method::DELETE, &format!("/api/v1/lists/{SOME_ID}"), Web),
        route(Method::PUT, &favorite, Web),
        route(Method::DELETE, &favorite, Web),
        route(Method::GET, "/api/v1/users/me", Assistant),
        route(Method::PATCH, "/api/v1/users/me", Web),
        route(Method::DELETE, "/api/v1/users/me", Web),
        route(Method::GET, "/api/v1/users/me/export", Web),
        route(Method::PUT, "/api/v1/users/me/password", Web),
        route(Method::POST, "/api/v1/users/me/google", Web),
        route(Method::DELETE, "/api/v1/users/me/google", Web),
        route(Method::POST, "/api/v1/users/me/email/confirmation", Web),
        route(Method::GET, "/api/v1/auth/sessions", Web),
        route(
            Method::DELETE,
            &format!("/api/v1/auth/sessions/{SOME_ID}"),
            Web,
        ),
        route(Method::POST, "/api/v1/users/me/avatar", Web),
        route(Method::DELETE, "/api/v1/users/me/avatar", Web),
        route(Method::POST, "/api/v1/feedback", Web),
        route(Method::GET, "/api/v1/inbox", Web),
        route(
            Method::GET,
            &format!("/api/v1/entries/{SOME_ID}/comments"),
            Web,
        ),
        route(
            Method::PUT,
            &format!("/api/v1/entries/{SOME_ID}/comment"),
            Web,
        ),
        route(
            Method::DELETE,
            &format!("/api/v1/entries/{SOME_ID}/comment"),
            Web,
        ),
        route(
            Method::POST,
            &format!("/api/v1/comments/{SOME_ID}/report"),
            Web,
        ),
        route(Method::GET, "/api/v1/friends", Web),
        route(Method::POST, "/api/v1/friends/requests", Web),
        route(Method::PUT, "/api/v1/friends/persona", Web),
        route(Method::DELETE, "/api/v1/friends/persona", Web),
        route(Method::PUT, "/api/v1/blocks/persona", Web),
        route(Method::DELETE, "/api/v1/blocks/persona", Web),
        route(Method::GET, "/api/v1/users/persona", Web),
        route(
            Method::POST,
            &format!("/api/v1/inbox/reports/{SOME_ID}/resolve"),
            Web,
        ),
        route(Method::GET, "/api/v1/forum/overview", Web),
        route(Method::GET, "/api/v1/forum/posts", Web),
        route(Method::POST, "/api/v1/forum/posts", Web),
        route(Method::GET, &format!("/api/v1/forum/posts/{SOME_ID}"), Web),
        route(Method::PUT, &format!("/api/v1/forum/posts/{SOME_ID}"), Web),
        route(
            Method::DELETE,
            &format!("/api/v1/forum/posts/{SOME_ID}"),
            Web,
        ),
        route(
            Method::PUT,
            &format!("/api/v1/forum/posts/{SOME_ID}/vote"),
            Web,
        ),
        route(
            Method::DELETE,
            &format!("/api/v1/forum/posts/{SOME_ID}/vote"),
            Web,
        ),
        route(
            Method::POST,
            &format!("/api/v1/forum/posts/{SOME_ID}/report"),
            Web,
        ),
        route(
            Method::GET,
            &format!("/api/v1/forum/posts/{SOME_ID}/replies"),
            Web,
        ),
        route(
            Method::POST,
            &format!("/api/v1/forum/posts/{SOME_ID}/replies"),
            Web,
        ),
        route(
            Method::PUT,
            &format!("/api/v1/forum/replies/{SOME_ID}"),
            Web,
        ),
        route(
            Method::DELETE,
            &format!("/api/v1/forum/replies/{SOME_ID}"),
            Web,
        ),
        route(
            Method::POST,
            &format!("/api/v1/forum/replies/{SOME_ID}/report"),
            Web,
        ),
        route(
            Method::POST,
            &format!("/api/v1/inbox/forum-reports/{SOME_ID}/resolve"),
            Web,
        ),
        route(
            Method::DELETE,
            &format!("/api/v1/inbox/suspended/{SOME_ID}"),
            Web,
        ),
        route(
            Method::GET,
            &format!("/api/v1/inbox/{SOME_ID}/screenshot"),
            Web,
        ),
        route(Method::POST, &format!("/api/v1/inbox/{SOME_ID}/done"), Web),
        route(Method::GET, "/api/v1/stats/overview", AnyDevice),
        route(Method::GET, "/api/v1/external/search?q=ab", AnyDevice),
        route(
            Method::GET,
            "/api/v1/external/games/playtime?title=",
            AnyDevice,
        ),
        route(Method::GET, "/api/v1/devices/", Web),
        route(Method::POST, "/api/v1/devices/pair", Web),
        route(Method::POST, "/api/v1/devices/assistant", Web),
        route(Method::DELETE, &format!("/api/v1/devices/{SOME_ID}"), Web),
        route(Method::POST, "/api/v1/recommendations/generate", Web),
        route(Method::POST, "/api/v1/discover/youtube/analyze", Web),
        route(Method::POST, "/api/v1/ai/chat", Web),
        route(Method::GET, "/api/v1/ai/conversations", Web),
        route(Method::GET, &conversation, Web),
        route(Method::DELETE, &conversation, Web),
        route(
            Method::POST,
            &format!("{conversation}/proposals/{SOME_ID}/save"),
            Web,
        ),
        route(
            Method::POST,
            &format!("{conversation}/proposals/{SOME_ID}/discard"),
            Web,
        ),
        route(Method::POST, "/api/v1/ai/recommendations", Web),
        route(Method::POST, "/api/v1/ai/youtube", Web),
        route(Method::POST, "/api/v1/import/parse", Web),
        route(Method::POST, "/api/v1/import/execute", Web),
    ]
}

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    /// Solo la sesión web.
    Web,
    /// Sesión web o token de asistente (MCP).
    Assistant,
    /// También el token de la extensión.
    AnyDevice,
}

impl Api {
    async fn probe(&self, method: &Method, path: &str, token: &str) -> (StatusCode, Value) {
        let request = self.request(method.clone(), path, token);
        let request = if *method == Method::GET || *method == Method::DELETE {
            request
        } else {
            request.json(&json!({}))
        };
        send(request).await
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn private_routes_reject_missing_forged_expired_and_orphan_sessions() {
    let api = Api::start().await;
    let user = api.session().await;
    let expired = encode(
        &Header::new(Algorithm::HS256),
        &json!({"sub": user.id, "exp": Utc::now().timestamp() - 120}),
        &EncodingKey::from_secret(KEY.as_bytes()),
    )
    .unwrap();
    let forged = encode(
        &Header::new(Algorithm::HS256),
        &json!({"sub": user.id, "exp": Utc::now().timestamp() + 600}),
        &EncodingKey::from_secret(b"otra-clave-que-no-es-la-del-servidor"),
    )
    .unwrap();
    // Firmado y vigente, pero de un usuario que ya no existe.
    let orphan = token_for(Uuid::new_v4());
    for (method, path, _) in protected_routes() {
        for token in ["", "basura", &expired, &forged, &orphan, "dt_inventado"] {
            let (status, body) = api.probe(&method, &path, token).await;
            assert_eq!(
                status,
                StatusCode::UNAUTHORIZED,
                "{method} {path} {token:?} {body}"
            );
        }
    }
    assert_eq!(
        api.get("/health", "").await,
        (StatusCode::OK, json!({"status": "ok"}))
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn device_tokens_only_reach_the_routes_of_their_scope() {
    let api = Api::start().await;
    let owner = api.session().await;
    let (_, companion) = api.companion(&owner).await;
    let (status, assistant) = api
        .post(
            "/api/v1/devices/assistant",
            &owner.token,
            json!({"device_name": "MCP"}),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{assistant}");
    let assistant = assistant["device_token"].as_str().unwrap();

    for (method, path, scope) in protected_routes() {
        for (token, allowed) in [
            (companion.as_str(), scope == Scope::AnyDevice),
            (assistant, scope != Scope::Web),
        ] {
            let (status, body) = api.probe(&method, &path, token).await;
            assert_eq!(
                status != StatusCode::UNAUTHORIZED,
                allowed,
                "{method} {path}: {status} {body}"
            );
        }
    }

    // La extensión sigue pudiendo hacer su trabajo completo.
    let id = api.game(&companion, "Hades").await;
    let (status, _) = api
        .post(
            &format!("/api/v1/entries/{id}/progress"),
            &companion,
            json!({"new_value": 2}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, history) = api
        .get(
            &format!("/api/v1/entries/{id}/progress/history"),
            &owner.token,
        )
        .await;
    assert_eq!(history["events"][0]["source"], "browser_extension");
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_device_unpairs_itself_and_no_other() {
    let api = Api::start().await;
    let owner = api.session().await;
    let (gone, token) = api.companion(&owner).await;
    let (kept, other) = api.companion(&owner).await;
    let path = "/api/v1/devices/unpair";

    let request = api.request(Method::POST, path, &token);
    assert_eq!(send(request).await.0, StatusCode::NO_CONTENT);

    let entries = "/api/v1/entries/";
    assert_eq!(api.get(entries, &token).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(api.get(entries, &other).await.0, StatusCode::OK);
    let (_, list) = api.get("/api/v1/devices/", &owner.token).await;
    let ids: Vec<_> = list["devices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|device| device["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [kept.as_str()], "{gone}");

    // Repetirlo, sin token o con la sesión web, no revoca nada.
    for token in [token.as_str(), "", "basura", &owner.token] {
        let request = api.request(Method::POST, path, token);
        assert_eq!(send(request).await.0, StatusCode::UNAUTHORIZED, "{token}");
    }
    assert_eq!(api.get(entries, &other).await.0, StatusCode::OK);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn another_user_cannot_see_or_change_an_entry() {
    let api = Api::start().await;
    let owner = api.session().await;
    let intruder = api.session().await;
    let id = api.game(&owner.token, "Celeste").await;
    let path = format!("/api/v1/entries/{id}");
    let progress = api
        .post(
            &format!("{path}/progress"),
            &owner.token,
            json!({"new_value": 3}),
        )
        .await;
    assert_eq!(progress.0, StatusCode::OK);
    let before = api.get(&path, &owner.token).await;

    let not_found = (
        StatusCode::NOT_FOUND,
        json!({"detail": "Entrada no encontrada"}),
    );
    let token = &intruder.token;
    assert_eq!(api.get(&path, token).await, not_found);
    assert_eq!(
        api.put(&path, token, json!({"title": "Robada"})).await,
        not_found
    );
    assert_eq!(api.delete(&path, token).await, not_found);
    assert_eq!(
        api.post(&format!("{path}/progress"), token, json!({"new_value": 9}))
            .await,
        not_found
    );
    assert_eq!(
        api.post(&format!("{path}/progress/reset"), token, json!({}))
            .await,
        not_found
    );
    assert_eq!(
        api.get(&format!("{path}/progress/history"), token).await,
        not_found
    );
    let (_, list) = api.get("/api/v1/entries/", token).await;
    assert_eq!(list["total"], 0);
    let (_, stats) = api.get("/api/v1/stats/overview", token).await;
    assert_eq!(stats["total_entries"], 0);
    assert_eq!(stats["total_progress"], json!({}));

    assert_eq!(api.get(&path, &owner.token).await, before);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn devices_are_paired_once_listed_and_revoked_only_by_their_owner() {
    let api = Api::start().await;
    let owner = api.session().await;
    let intruder = api.session().await;

    let (status, pairing) = api
        .post("/api/v1/devices/pair", &owner.token, json!({}))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(pairing["expires_in"], 300);
    let code = pairing["pairing_code"].as_str().unwrap().to_owned();
    assert_eq!(code.len(), 6);
    // Un código sin activar no es un dispositivo.
    let (_, list) = api.get("/api/v1/devices/", &owner.token).await;
    assert_eq!(list["devices"], json!([]));

    let activation = json!({"pairing_code": code.to_lowercase(), "device_name": "  Firefox  "});
    let (status, device) = api
        .post("/api/v1/devices/activate", "", activation.clone())
        .await;
    assert_eq!(status, StatusCode::OK, "{device}");
    assert_eq!(device["device_name"], "Firefox");
    let token = device["device_token"].as_str().unwrap();
    assert!(token.starts_with("dt_"));
    let (status, _) = api.post("/api/v1/devices/activate", "", activation).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "el código es de un solo uso");
    // Solo se guarda el hash del token.
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM device_tokens WHERE id = $1")
        .bind(Uuid::parse_str(device["device_id"].as_str().unwrap()).unwrap())
        .fetch_one(&api.db)
        .await
        .unwrap();
    assert_ne!(stored, token);

    let (_, list) = api.get("/api/v1/devices/", &owner.token).await;
    assert_eq!(list["devices"].as_array().unwrap().len(), 1);
    assert_eq!(list["devices"][0]["id"], device["device_id"]);
    let (_, list) = api.get("/api/v1/devices/", &intruder.token).await;
    assert_eq!(list["devices"], json!([]));

    let path = format!("/api/v1/devices/{}", device["device_id"].as_str().unwrap());
    let (status, _) = api.delete(&path, &intruder.token).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(api.get("/api/v1/entries/", token).await.0, StatusCode::OK);
    let (status, _) = api.delete(&path, &owner.token).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        api.get("/api/v1/entries/", token).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn expired_codes_expired_tokens_and_the_device_limit_are_enforced() {
    let api = Api::start().await;
    let owner = api.session().await;

    let (_, pairing) = api
        .post("/api/v1/devices/pair", &owner.token, json!({}))
        .await;
    sqlx::query(
        "UPDATE device_tokens SET pairing_expires_at = now() - interval '1 second'
         WHERE user_id = $1",
    )
    .bind(owner.id)
    .execute(&api.db)
    .await
    .unwrap();
    let (status, _) = api
        .post(
            "/api/v1/devices/activate",
            "",
            json!({"pairing_code": pairing["pairing_code"], "device_name": "Tarde"}),
        )
        .await;
    assert_eq!(status, StatusCode::GONE);

    let (device_id, token) = api.companion(&owner).await;
    sqlx::query("UPDATE device_tokens SET expires_at = now() - interval '1 second' WHERE id = $1")
        .bind(Uuid::parse_str(&device_id).unwrap())
        .execute(&api.db)
        .await
        .unwrap();
    assert_eq!(
        api.get("/api/v1/entries/", &token).await.0,
        StatusCode::UNAUTHORIZED
    );

    let owner = api.session().await;
    for _ in 0..5 {
        api.companion(&owner).await;
    }
    for (path, body) in [
        ("/api/v1/devices/pair", json!({})),
        ("/api/v1/devices/assistant", json!({"device_name": "Sexto"})),
    ] {
        let (status, body) = api.post(path, &owner.token, body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{path} {body}");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn register_and_login_hash_the_password_and_do_not_reveal_accounts() {
    let api = Api::start().await;
    let name = Uuid::new_v4().simple().to_string();
    let password = "contraseña-segura";
    let (status, registered) = api
        .post(
            "/api/v1/auth/register",
            "",
            json!({"email": format!("  {}@Example.COM ", name.to_uppercase()), "password": password}),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{registered}");
    let email = format!("{name}@example.com");
    assert_eq!(registered["user"]["email"], email);
    assert!(!registered.to_string().contains(password));
    assert!(!registered.to_string().contains("hashed_password"));
    let token = registered["access_token"].as_str().unwrap();
    let (status, profile) = api.get("/api/v1/users/me", token).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(profile["id"], registered["user"]["id"]);

    let hash: String = sqlx::query_scalar("SELECT hashed_password FROM users WHERE email = $1")
        .bind(&email)
        .fetch_one(&api.db)
        .await
        .unwrap();
    assert!(hash.starts_with("$2"), "bcrypt");

    let (status, body) = api
        .post(
            "/api/v1/auth/register",
            "",
            json!({"email": email.to_uppercase(), "password": "otra-distinta"}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["detail"], "Ya existe una cuenta con este email");

    let login = |email: String, password: &str| {
        let body = json!({"email": email, "password": password});
        api.post("/api/v1/auth/login", "", body)
    };
    let (status, body) = login(email.to_uppercase(), password).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["token_type"], "bearer");
    let access = body["access_token"].as_str().unwrap();
    assert_eq!(
        api.get("/api/v1/users/me", access).await.1["email"],
        email.as_str()
    );

    // Cuenta de Google: existe, pero no tiene contraseña.
    let google = format!("g{name}@example.com");
    sqlx::query(
        "INSERT INTO users (id, email, provider, provider_id) VALUES ($1, $2, 'google', $3)",
    )
    .bind(Uuid::new_v4())
    .bind(&google)
    .bind(&name)
    .execute(&api.db)
    .await
    .unwrap();

    let rejected = (
        StatusCode::UNAUTHORIZED,
        json!({"detail": "Email o contraseña incorrectos"}),
    );
    let start = Instant::now();
    assert_eq!(login(email.clone(), "incorrecta-123").await, rejected);
    let wrong_password = start.elapsed();
    for account in [format!("nadie{name}@example.com"), google] {
        let start = Instant::now();
        assert_eq!(login(account, password).await, rejected);
        // Sin el hash de relleno responderían en milisegundos y delatarían la cuenta.
        assert!(
            start.elapsed() > wrong_password / 3,
            "{:?} frente a {wrong_password:?}",
            start.elapsed()
        );
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn account_routes_are_rate_limited_with_retry_after() {
    let api = Api::with(AccountConfig {
        rate_limit_register: "2/minute".into(),
        rate_limit_login: "2/minute".into(),
        ..AccountConfig::default()
    })
    .await;
    let email = format!("{}@example.com", Uuid::new_v4().simple());
    let credentials = json!({"email": email, "password": "contraseña-segura"});
    for (path, body) in [
        ("/api/v1/auth/register", credentials.clone()),
        ("/api/v1/auth/login", credentials.clone()),
        ("/api/v1/auth/google", json!({"id_token": "cualquiera"})),
        (
            "/api/v1/devices/activate",
            json!({"pairing_code": "ABCDEF", "device_name": "Prueba"}),
        ),
    ] {
        for _ in 0..2 {
            let (status, _) = api.post(path, "", body.clone()).await;
            assert_ne!(status, StatusCode::TOO_MANY_REQUESTS, "{path}");
        }
        let response = api
            .request(Method::POST, path, "")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS, "{path}");
        let wait: u64 = response.headers()["retry-after"]
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!((1..=60).contains(&wait));
        let body: Value = response.json().await.unwrap();
        assert_eq!(
            body["detail"],
            format!("Demasiadas peticiones. Intenta de nuevo en {wait} segundos.")
        );
    }
    for _ in 0..10 {
        assert_eq!(api.get("/health", "").await.0, StatusCode::OK);
    }
}

/// Emisor de Google falso: el router descarga sus claves y los tokens se firman aquí.
async fn google_api() -> Api {
    let keys = Router::new().route(
        "/keys",
        get(|| async {
            Json(
                serde_json::from_str::<Value>(include_str!(
                    "../tests/fixtures/google-test-jwks.json"
                ))
                .unwrap(),
            )
        }),
    );
    Api::with(AccountConfig {
        google_client_id: "client-fixture".into(),
        google_jwks_url: format!("{}/keys", serve(keys).await),
        ..unlimited()
    })
    .await
}

fn google_token(email: &str, sub: &str, verified: bool) -> Value {
    let pem = include_str!("../tests/fixtures/google-test-only.pem.fixture");
    let der: String = pem
        .lines()
        .filter(|line| !line.starts_with("-----"))
        .collect();
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("fixture".to_owned());
    let now = Utc::now().timestamp();
    let claims = json!({
        "iss": "https://accounts.google.com", "aud": "client-fixture",
        "iat": now, "exp": now + 60,
        "email": email, "sub": sub, "email_verified": verified,
    });
    let key = EncodingKey::from_rsa_der(&STANDARD.decode(der).unwrap());
    json!({"id_token": encode(&header, &claims, &key).unwrap()})
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn google_sign_in_creates_once_and_never_takes_over_an_account() {
    let api = google_api().await;
    let name = Uuid::new_v4().simple().to_string();
    let email = format!("{name}@example.com");
    let path = "/api/v1/auth/google";
    let sign_in =
        |email: &str, sub: &str, verified| api.post(path, "", google_token(email, sub, verified));

    let (status, unverified) = sign_in(&email, &name, false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{unverified}");

    let (status, created) = sign_in(&email.to_uppercase(), &name, true).await;
    assert_eq!(status, StatusCode::OK, "{created}");
    assert_eq!(created["user"]["email"], email);
    let access = created["access_token"].as_str().unwrap();
    assert_eq!(api.get("/api/v1/users/me", access).await.0, StatusCode::OK);
    let (_, again) = sign_in(&email, &name, true).await;
    assert_eq!(again["user"]["id"], created["user"]["id"]);

    let (status, body) = sign_in(&email, &format!("otro-{name}"), true).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["detail"], "Email ya vinculado a otra cuenta de Google");

    let local = format!("l{name}@example.com");
    let (status, _) = api
        .post(
            "/api/v1/auth/register",
            "",
            json!({"email": local, "password": "contraseña-segura"}),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, body) = sign_in(&local, &format!("local-{name}"), true).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(body["detail"].as_str().unwrap().contains("vincula Google"));
    let provider: Option<String> =
        sqlx::query_scalar("SELECT provider_id FROM users WHERE email = $1")
            .bind(&local)
            .fetch_one(&api.db)
            .await
            .unwrap();
    assert_eq!(provider, None, "la cuenta local no se vincula sola");

    let (status, _) = api
        .post(path, "", json!({"id_token": "no-es-un-jwt"}))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = api.post(path, "", json!({})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = Api::start()
        .await
        .post(path, "", json!({"id_token": "x"}))
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn catalog_routes_validate_the_query() {
    let api = Api::start().await;
    let user = api.session().await;
    // Con `type=game` y sin credenciales de IGDB no sale ninguna petición.
    let (status, body) = api
        .get("/api/v1/external/search?q=hades&type=game", &user.token)
        .await;
    assert_eq!((status, body), (StatusCode::OK, json!({"results": []})));
    let (status, body) = api
        .get("/api/v1/external/games/playtime?title=Hades", &user.token)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"title": "Hades", "playtime_hours": null}));

    for (path, expected) in [
        ("search?q=ab", StatusCode::BAD_REQUEST),
        ("search?q=%20%20ab%20%20", StatusCode::BAD_REQUEST),
        ("search", StatusCode::UNPROCESSABLE_ENTITY),
        ("search?q=hades&type=book", StatusCode::UNPROCESSABLE_ENTITY),
        ("games/playtime?title=%20", StatusCode::BAD_REQUEST),
        ("games/playtime", StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let (status, body) = api
            .get(&format!("/api/v1/external/{path}"), &user.token)
            .await;
        assert_eq!(status, expected, "{path} {body}");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn routes_that_call_the_catalogs_are_limited_per_user() {
    let api = Api::start().await;
    let user = api.session().await;
    let other = api.session().await;
    for (method, path, body, limit) in [
        // Con `type=game` y sin credenciales de IGDB no sale ninguna petición.
        (
            Method::GET,
            "/api/v1/external/search?q=hades&type=game",
            None,
            30,
        ),
        (
            Method::GET,
            "/api/v1/external/games/playtime?title=Hades",
            None,
            30,
        ),
        (
            Method::POST,
            "/api/v1/import/execute",
            Some(json!({"entries": []})),
            10,
        ),
    ] {
        let call = |token: &str| {
            let request = api.request(method.clone(), path, token);
            match &body {
                Some(body) => request.json(body),
                None => request,
            }
            .send()
        };
        for _ in 0..limit {
            let status = call(&user.token).await.unwrap().status();
            assert_ne!(status, StatusCode::TOO_MANY_REQUESTS, "{path}");
        }
        let blocked = call(&user.token).await.unwrap();
        assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS, "{path}");
        assert!(blocked.headers().contains_key("retry-after"));
        let status = call(&other.token).await.unwrap().status();
        assert_ne!(status, StatusCode::TOO_MANY_REQUESTS, "{path}: otra cuenta");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_registration_that_loses_the_race_for_an_email_gets_a_conflict() {
    let api = Api::start().await;
    let email = format!("{}@example.com", Uuid::new_v4().simple());
    // La «otra petición»: ha insertado el mismo email y aún no ha confirmado.
    let mut winner = api.db.begin().await.unwrap();
    sqlx::query("INSERT INTO users (id, email) VALUES ($1, $2)")
        .bind(Uuid::new_v4())
        .bind(&email)
        .execute(&mut *winner)
        .await
        .unwrap();
    let request = api.post(
        "/api/v1/auth/register",
        "",
        json!({"email": email, "password": "contraseña-segura"}),
    );
    let ((status, body), ()) = tokio::join!(request, commit_when_blocked(&api.db, winner));
    assert_eq!(
        (status, body),
        (
            StatusCode::CONFLICT,
            json!({"detail": "Ya existe una cuenta con este email"})
        )
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_google_sign_in_that_loses_the_race_uses_the_account_only_if_it_is_the_same_person() {
    let api = google_api().await;
    for same_person in [true, false] {
        let name = Uuid::new_v4().simple().to_string();
        let email = format!("{name}@example.com");
        let winner_sub = if same_person {
            name.clone()
        } else {
            format!("otra-{name}")
        };
        let mut winner = api.db.begin().await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, email, provider, provider_id) VALUES ($1, $2, 'google', $3)",
        )
        .bind(Uuid::new_v4())
        .bind(&email)
        .bind(&winner_sub)
        .execute(&mut *winner)
        .await
        .unwrap();
        let request = api.post("/api/v1/auth/google", "", google_token(&email, &name, true));
        let ((status, body), ()) = tokio::join!(request, commit_when_blocked(&api.db, winner));
        let expected = if same_person {
            StatusCode::OK
        } else {
            StatusCode::CONFLICT
        };
        assert_eq!(status, expected, "{body}");
    }
}

/// Confirma la «otra petición» cuando el INSERT del servidor ya espera al índice único.
async fn commit_when_blocked(db: &PgPool, winner: sqlx::Transaction<'_, sqlx::Postgres>) {
    for _ in 0..3000 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'
               AND query LIKE 'INSERT INTO users%'",
        )
        .fetch_one(db)
        .await
        .unwrap();
        if waiting > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    winner.commit().await.unwrap();
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn json_routes_check_the_session_before_the_body_and_cap_its_size() {
    let api = Api::start().await;
    let user = api.session().await;
    let raw = |method: Method, path: &str, token: &str, body: Vec<u8>| {
        send(
            api.request(method, path, token)
                .header("content-type", "application/json")
                .body(body),
        )
    };
    let routes = [
        ("/api/v1/import/parse", 4),
        ("/api/v1/import/execute", 4),
        ("/api/v1/recommendations/generate", 2),
        ("/api/v1/discover/youtube/analyze", 2),
        ("/api/v1/ai/chat", 2),
        ("/api/v1/ai/recommendations", 2),
        ("/api/v1/ai/youtube", 2),
    ];
    for (path, mebibytes) in routes {
        // Sin sesión válida el JSON no llega a interpretarse: 401 y no 422.
        let (status, body) = raw(Method::POST, path, "basura", b"[{".to_vec()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path} {body}");
        let huge = vec![b' '; mebibytes * 1024 * 1024 + 1];
        let (status, _) = raw(Method::POST, path, &user.token, huge).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{path}");
    }
    let huge = vec![b' '; 64 * 1024 + 1];
    let (status, _) = raw(Method::PATCH, "/api/v1/users/me", &user.token, huge).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    // Las demás rutas, sin tope propio, no leen más de 128 KiB ni con sesión ni sin ella.
    let huge = vec![b' '; 128 * 1024 + 1];
    let (status, _) = raw(Method::POST, "/api/v1/auth/login", "", huge).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    // Un JSON pequeño con muchísimos valores no llega a interpretarse.
    let dense = format!("[{}0]", "0,".repeat(100_000)).into_bytes();
    let (status, body) = raw(Method::POST, "/api/v1/import/execute", &user.token, dense).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["detail"], "El JSON tiene demasiados elementos");
    // Las comas dentro de un texto no cuentan.
    let text = json!({"username": ",".repeat(50_000), "bio": "\"{[,".repeat(100)});
    let (_, body) = send(
        api.request(Method::PATCH, "/api/v1/users/me", &user.token)
            .json(&text),
    )
    .await;
    assert_ne!(body["detail"], "El JSON tiene demasiados elementos");
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_official_export_is_read_without_spending_ai_quota() {
    let api = Api::start().await;
    let user = api.session().await;
    let xml = "<myanimelist><anime><series_title>Akira</series_title><my_score>9</my_score>\
               <my_status>Completed</my_status></anime></myanimelist>";
    let body = json!({"source": "text", "content": xml});

    let response = api
        .request(Method::POST, "/api/v1/import/parse", &user.token)
        .json(&body)
        .send()
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let parsed: Value = response.json().await.unwrap();
    assert_eq!(parsed["entries"][0]["title"], "Akira");
    assert_eq!(parsed["entries"][0]["rating"], 9);
    let used: i64 = sqlx::query_scalar("SELECT count(*) FROM ai_usage WHERE user_id = $1")
        .bind(user.id)
        .fetch_one(&api.db)
        .await
        .unwrap();
    assert_eq!(used, 0);
    // Sin cupo de IA lo frena su propio límite: cada fichero consulta a AniList.
    let mut last = StatusCode::OK;
    for _ in 0..5 {
        let request = api.request(Method::POST, "/api/v1/import/parse", &user.token);
        last = request.json(&body).send().await.unwrap().status();
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}
