//! Análisis de canales con la API de YouTube, las transcripciones y el modelo falsos.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{Json, Router, extract::Query, http::StatusCode, routing::get};
use reqwest::{Client, Url};
use serde_json::{Value, json};

use super::YoutubeClient;
use crate::{
    error::ApiError,
    support_tests::{SPEND, database, fake_llm, new_user, serve},
    youtube_service::{analyze, channels},
};

/// API de datos con un vídeo por canal. El canal `vacio` no tiene ninguno y `roto`
/// responde algo que no es un canal. No hay transcripciones.
async fn youtube() -> YoutubeClient {
    let api = Router::new()
        .route(
            "/channels",
            get(|Query(query): Query<HashMap<String, String>>| async move {
                let id = query.get("id").or_else(|| query.get("forHandle")).unwrap();
                if id == "roto" {
                    return Json(json!({"items": [{"id": "roto"}]}));
                }
                Json(json!({"items": [{
                    "id": id, "statistics": {},
                    "snippet": {"title": format!("Canal {id}"), "description": ""},
                }]}))
            }),
        )
        .route(
            "/search",
            get(|Query(query): Query<HashMap<String, String>>| async move {
                let channel = &query["channelId"];
                let items = if channel == "vacio" {
                    json!([])
                } else {
                    json!([{"id": {"videoId": format!("video-{channel}")}, "snippet": {
                        "title": format!("Top de {channel}"), "description": "Elden Ring y Monster",
                        "publishedAt": "2026-12-01T00:00:00Z", "channelTitle": channel,
                    }}])
                };
                Json(json!({"items": items}))
            }),
        );
    let base = Url::parse(&format!("{}/", serve(api).await)).unwrap();
    let watch = Router::new().fallback(|| async { StatusCode::NOT_FOUND });
    YoutubeClient {
        api_base: base,
        watch_base: Url::parse(&format!("{}/", serve(watch).await)).unwrap(),
        api_key: "clave-de-prueba".into(),
        data_timeout: Duration::from_secs(5),
        transcript_timeout: Duration::from_secs(5),
        http: Client::new(),
        video_cache: HashMap::new(),
    }
}

fn mention(title: &str, kind: &str, opinion: &str) -> Value {
    json!({"title": title, "type": kind, "opinion": opinion, "rating": 9,
           "channel_name": "Canal uno", "video_title": "Top",
           "video_url": "https://www.youtube.com/watch?v=x"})
}

fn urls(ids: &[&str]) -> Vec<String> {
    ids.iter()
        .map(|id| format!("https://www.youtube.com/channel/{id}"))
        .collect()
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn mentions_are_marked_against_the_own_collection_and_invalid_ones_dropped() {
    let _guard = SPEND.lock().await;
    let db = database().await;
    let user = new_user(&db).await;
    let other = new_user(&db).await;
    for (owner, title) in [(user, "ELDEN RING"), (other, "Monster")] {
        sqlx::query(
            "INSERT INTO entries (id, user_id, title, type, status)
             VALUES ($1, $2, $3, 'game', 'completed')",
        )
        .bind(uuid::Uuid::new_v4())
        .bind(owner)
        .bind(title)
        .execute(&db)
        .await
        .unwrap();
    }
    let prompts = Arc::new(Mutex::new(Vec::new()));
    let llm = fake_llm({
        let prompts = prompts.clone();
        move |prompt| {
            prompts.lock().unwrap().push(prompt.to_owned());
            let mut incomplete = mention("Sin vídeo", "game", "positive");
            incomplete.as_object_mut().unwrap().remove("video_url");
            json!([
                mention("Elden Ring", "game", "positive"),
                mention("Monster", "anime", "mixed"),
                mention("Berserk", "manga", "negative"),
                mention("Tipo raro", "podcast", "positive"),
                mention("Opinión rara", "game", "meh"),
                incomplete,
            ])
            .to_string()
        }
    })
    .await;
    // Una URL que no es de un canal se ignora sin romper el análisis.
    let mut channels = urls(&["uno", "vacio"]);
    channels.push("https://www.youtube.com/@dos".into());
    channels.push("no-es-una-url".into());

    let response = analyze(&db, youtube().await, &llm, user, channels)
        .await
        .unwrap_or_else(|error| panic!("{error:?}"));

    let prompt = prompts.lock().unwrap().join("");
    // Sin transcripción se analiza el título y la descripción.
    assert!(
        prompt.contains("TRANSCRIPT: Top de uno. Elden Ring y Monster"),
        "{prompt}"
    );
    assert!(prompt.contains("CHANNEL: Canal uno"));
    let text = response.chat_text();
    assert!(text.contains("Elden Ring (game, ya en tu lista)"), "{text}");
    assert!(text.contains("Monster (anime, nuevo)"), "{text}");
    let body = serde_json::to_value(&response).unwrap();
    let found: Vec<_> = body["suggestions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                item["title"].as_str().unwrap(),
                item["in_collection"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [("Elden Ring", true), ("Monster", false), ("Berserk", false)]
    );
    assert_eq!(body["metadata"]["channels_analyzed"], 2);
    assert_eq!(body["metadata"]["videos_analyzed"], 2);
    assert_eq!(body["metadata"]["titles_found"], 3);
    assert_eq!(body["metadata"]["new_suggestions"], 2);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn channels_without_videos_skip_the_model_and_broken_answers_fail() {
    let _guard = SPEND.lock().await;
    let db = database().await;
    let user = new_user(&db).await;
    let llm = fake_llm(|_| panic!("sin vídeos no se llama al modelo")).await;

    let response = analyze(&db, youtube().await, &llm, user, urls(&["vacio"]))
        .await
        .unwrap_or_else(|error| panic!("{error:?}"));
    assert_eq!(
        response.chat_text(),
        "No encontré menciones de anime, manga, videojuegos, series ni películas en esos canales."
    );
    let body = serde_json::to_value(&response).unwrap();
    assert_eq!(body["suggestions"], json!([]));
    assert_eq!(body["metadata"]["videos_analyzed"], 0);

    let result = analyze(&db, youtube().await, &llm, user, urls(&["roto"])).await;
    assert!(matches!(
        result,
        Err(ApiError::Provider(StatusCode::INTERNAL_SERVER_ERROR, detail))
            if detail.starts_with("Error al analizar canales de YouTube")
    ));
}

#[tokio::test]
async fn a_channel_that_does_not_exist_does_not_spend_a_search() {
    let searches: Arc<Mutex<Vec<String>>> = Arc::default();
    let api = Router::new()
        .route("/channels", get(|| async { Json(json!({"items": []})) }))
        .route(
            "/search",
            get({
                let searches = searches.clone();
                move |Query(query): Query<HashMap<String, String>>| async move {
                    searches.lock().unwrap().push(query["q"].clone());
                    Json(json!({"items": []}))
                }
            }),
        );
    let mut client = youtube().await;
    client.api_base = Url::parse(&format!("{}/", serve(api).await)).unwrap();

    for path in ["@noexiste", "user/noexiste", "c/personalizado"] {
        let url = format!("https://www.youtube.com/{path}");
        assert_eq!(client.channel_id(&url).await.unwrap(), None, "{path}");
    }

    // Un nombre `/c/` no lo resuelve `channels`: es el único que hay que buscar.
    assert_eq!(*searches.lock().unwrap(), ["personalizado"]);
}

#[test]
fn accepts_between_one_and_five_channels() {
    for count in [1, 5] {
        assert!(channels(&json!({"channel_urls": vec!["u"; count]})).is_ok());
    }
    for body in [
        json!({"channel_urls": []}),
        json!({"channel_urls": vec!["u"; 6]}),
        json!({"channel_urls": "u"}),
        json!({"channel_urls": [1]}),
        json!({}),
    ] {
        assert!(
            matches!(channels(&body), Err(ApiError::Invalid(_))),
            "{body}"
        );
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn chat_suggestions_are_saved_in_the_conversation() {
    let _guard = SPEND.lock().await;
    let db = database().await;
    let user = new_user(&db).await;
    let llm = fake_llm(|_| json!([mention("Berserk", "manga", "positive")]).to_string()).await;

    let response =
        crate::glyphai_service::youtube(&db, youtube().await, &llm, user, None, urls(&["uno"]))
            .await
            .unwrap_or_else(|error| panic!("{error:?}"));

    let id = serde_json::to_value(&response).unwrap()["conversation_id"]
        .as_str()
        .unwrap()
        .parse::<uuid::Uuid>()
        .unwrap();
    let messages: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT role::text, content, metadata->'suggestions'->0->>'title'
         FROM chat_messages WHERE conversation_id = $1 ORDER BY created_at",
    )
    .bind(id)
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].0, "user");
    assert!(messages[0].1.ends_with("/channel/uno"));
    assert!(messages[1].1.contains("Berserk (manga, nuevo)"));
    assert_eq!(messages[1].2.as_deref(), Some("Berserk"));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_paused_model_does_not_give_the_youtube_quota_back() {
    let _guard = SPEND.lock().await;
    let db = database().await;
    let user = new_user(&db).await;
    // Un gasto que ya llena el mes: la reserva del modelo choca con la pausa.
    let spend = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ai_calls(id,user_id,kind,model,input_tokens,output_tokens,cost_usd)
         VALUES ($1,$2,'import','test',1,1,1000)",
    )
    .bind(spend)
    .bind(user)
    .execute(&db)
    .await
    .unwrap();
    let llm = fake_llm(|_| panic!("con la IA en pausa no se llama al modelo")).await;

    let result = analyze(&db, youtube().await, &llm, user, urls(&["uno"])).await;

    sqlx::query("DELETE FROM ai_calls WHERE id = $1")
        .bind(spend)
        .execute(&db)
        .await
        .unwrap();
    assert!(matches!(result, Err(ApiError::GlyphAiPaused)));
    let used: i64 = sqlx::query_scalar("SELECT count(*) FROM ai_usage WHERE user_id = $1")
        .bind(user)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(used, 1);
}
