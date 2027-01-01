//! Origen HTTP local para probar el descubrimiento sin red (solo tests).

use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

#[derive(Clone)]
pub(crate) enum Reply {
    Json(Value),
    Status(u16, Option<&'static str>),
    Hang,
}

#[derive(Clone, Default)]
struct Shared {
    requests: Arc<Mutex<Vec<(String, String)>>>,
    reply: Arc<Mutex<Option<Reply>>>,
}

/// Servidor que responde a cualquier ruta con la respuesta configurada, salvo `/token`,
/// que imita el token de Twitch, y guarda cada petición recibida.
pub(crate) struct FakeOrigin {
    pub(crate) url: String,
    shared: Shared,
}

impl FakeOrigin {
    pub(crate) async fn start(reply: Reply) -> Self {
        let shared = Shared::default();
        *shared.reply.lock().unwrap() = Some(reply);
        let app = Router::new().fallback(respond).with_state(shared.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self { url, shared }
    }

    pub(crate) fn set(&self, reply: Reply) {
        *self.shared.reply.lock().unwrap() = Some(reply);
    }

    /// Peticiones recibidas, incluidas las de token.
    pub(crate) fn count(&self) -> usize {
        self.shared.requests.lock().unwrap().len()
    }

    /// Cuerpos de las peticiones que no son de token.
    pub(crate) fn bodies(&self) -> Vec<String> {
        self.shared
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|(path, _)| path != "/token")
            .map(|(_, body)| body.clone())
            .collect()
    }

    pub(crate) fn paths(&self) -> Vec<String> {
        let requests = self.shared.requests.lock().unwrap();
        requests.iter().map(|(path, _)| path.clone()).collect()
    }
}

async fn respond(State(shared): State<Shared>, uri: Uri, body: Bytes) -> Response {
    let path = if uri.path() == "/token" {
        uri.path().to_owned()
    } else {
        uri.to_string()
    };
    shared
        .requests
        .lock()
        .unwrap()
        .push((path.clone(), String::from_utf8_lossy(&body).into_owned()));
    if path == "/token" {
        return Json(json!({"access_token": "token-de-prueba", "expires_in": 86_400}))
            .into_response();
    }
    let reply = shared.reply.lock().unwrap().clone();
    match reply {
        Some(Reply::Json(value)) => Json(value).into_response(),
        Some(Reply::Status(status, retry_after)) => {
            let status = StatusCode::from_u16(status).unwrap();
            match retry_after {
                Some(seconds) => (status, [(header::RETRY_AFTER, seconds)], "{}").into_response(),
                None => (status, "{}").into_response(),
            }
        }
        Some(Reply::Hang) | None => std::future::pending().await,
    }
}

/// Serie de AniList con todos los campos que pide el descubrimiento.
pub(crate) fn anime(
    id: i64,
    title: &str,
    popularity: i64,
    score: Option<i64>,
    genres: &[&str],
) -> Value {
    json!({
        "id": id,
        "title": {"english": title, "romaji": format!("{title} (romaji)")},
        "coverImage": {"large": format!("https://img.example/{id}.jpg"), "color": "#e4a15d"},
        "averageScore": score,
        "popularity": popularity,
        "episodes": 12,
        "studios": {"nodes": [{"name": "Madhouse"}]},
        "genres": genres,
        "season": "FALL",
        "seasonYear": 2026,
        "status": "RELEASING",
        "nextAiringEpisode": {"episode": 12, "airingAt": 1_797_602_400}
    })
}

pub(crate) fn anime_page(total: i64, popular: Vec<Value>, top_rated: Option<Vec<Value>>) -> Value {
    let mut data = json!({"popular": {"pageInfo": {"total": total}, "media": popular}});
    if let Some(top_rated) = top_rated {
        data["topRated"] = json!({"media": top_rated});
    }
    json!({"data": data})
}

pub(crate) fn manga(id: i64, title: &str) -> Value {
    json!({
        "id": id,
        "title": {"english": title, "romaji": "Romaji"},
        "coverImage": {"large": "https://img.example/m.jpg", "color": null},
        "averageScore": 85,
        "genres": ["Drama"],
        "chapters": 120,
        "startDate": {"year": 2026}
    })
}
