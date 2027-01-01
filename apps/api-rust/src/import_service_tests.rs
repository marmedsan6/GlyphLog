//! Troceado, análisis y guardado de una importación.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{Json, Router, routing::post};
use serde_json::{Value, json};
use uuid::Uuid;

use super::*;
use crate::{
    external_search::CatalogSettings,
    import_input::execute_request,
    support_tests::{SPEND, database, fake_llm, new_user, serve},
};

#[test]
fn long_lists_are_split_without_losing_or_reordering_entries() {
    assert_eq!(split_content("uno\ndos\ntres"), ["uno\ndos\ntres"]);
    let lines: Vec<_> = (0..65).map(|n| format!("Título {n:03}")).collect();
    let chunks = split_content(&lines.join("\r\n\r\n"));
    assert_eq!(chunks.len(), 3);
    assert_eq!(chunks.join("\n"), lines.join("\n"));
}

#[test]
fn chunks_are_bounded_in_bytes_without_dropping_content() {
    // Una sola línea enorme, como un JSON exportado sin saltos.
    let line = "🎮 juego,".repeat(20_000);
    let chunks = split_content(&line);
    assert!(chunks.iter().all(|chunk| chunk.len() <= MAX_CHUNK_BYTES));
    assert_eq!(chunks.concat(), line);
}

fn parsed(title: &str) -> Value {
    json!({"title": title, "type": "game", "status": "completed", "confidence": 0.9})
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_failing_chunk_or_item_does_not_lose_the_others() {
    let _guard = SPEND.lock().await;
    let db = database().await;
    let user = new_user(&db).await;
    let lines: Vec<_> = (0..90).map(|n| format!("Título {n:03}")).collect();
    let request =
        ParseRequest::parse(json!({"source": "text", "content": lines.join("\n")})).unwrap();
    let llm = fake_llm(|prompt| {
        if prompt.contains("Título 000") {
            let invalid = json!({"title": "Sin tipo", "status": "completed", "confidence": 1});
            json!([parsed("Primero"), invalid, parsed("Segundo")]).to_string()
        } else if prompt.contains("Título 030") {
            "no es JSON".into()
        } else {
            json!([parsed("Tercero")]).to_string()
        }
    })
    .await;

    let response = parse(&db, &llm, user, request)
        .await
        .unwrap_or_else(|error| panic!("{error:?}"));

    let titles: Vec<_> = response
        .entries
        .iter()
        .map(|entry| entry.title.as_str())
        .collect();
    assert_eq!(titles, ["Primero", "Segundo", "Tercero"]);
    assert_eq!(response.warnings.len(), 2, "{:?}", response.warnings);
    assert!(response.warnings[0].contains("bloque 2 de 3"));
    assert!(response.warnings[1].contains("no se han podido leer: 1."));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_long_analysis_stops_in_time_and_keeps_what_it_has() {
    let _guard = SPEND.lock().await;
    let db = database().await;
    let user = new_user(&db).await;
    let lines: Vec<_> = (0..90).map(|n| format!("Título {n:03}")).collect();
    let request =
        ParseRequest::parse(json!({"source": "text", "content": lines.join("\n")})).unwrap();
    let llm = fake_llm(|_| json!([parsed("Primero")]).to_string()).await;

    // Sin plazo solo cabe el primer bloque, que siempre se analiza.
    let response = parse_within(&db, &llm, user, request, Duration::ZERO)
        .await
        .unwrap_or_else(|error| panic!("{error:?}"));

    assert_eq!(response.entries.len(), 1);
    assert_eq!(response.warnings.len(), 1, "{:?}", response.warnings);
    assert!(response.warnings[0].contains("bloques 1 a 1 de 3"));
    assert!(response.warnings[0].contains("«Primero»"));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_oversized_list_is_rejected_before_calling_the_model() {
    let db = database().await;
    let user = new_user(&db).await;
    let lines = vec!["x"; CHUNK_ENTRIES * MAX_CHUNKS + 1].join("\n");
    let request = ParseRequest::parse(json!({"source": "text", "content": lines})).unwrap();
    let llm = fake_llm(|_| panic!("no debe llamar al modelo")).await;

    let result = parse(&db, &llm, user, request).await;

    assert!(matches!(result, Err(ApiError::Invalid(_))));
    let spent: i64 = sqlx::query_scalar("SELECT count(*) FROM ai_calls WHERE user_id = $1")
        .bind(user)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(spent, 0);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn the_import_holds_no_connection_while_waiting_for_the_catalog() {
    // Un pool de una sola conexión: si la importación la retiene, nadie más la consigue.
    let db = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("GLYPHLOG_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let user = new_user(&db).await;
    let free: Arc<Mutex<Vec<bool>>> = Arc::default();
    let app = Router::new()
        .route(
            "/token",
            post(|| async { Json(json!({"access_token": "t", "expires_in": 7200})) }),
        )
        .route(
            "/games",
            post({
                let (db, free) = (db.clone(), free.clone());
                move || {
                    let (db, free) = (db.clone(), free.clone());
                    async move {
                        let other =
                            tokio::time::timeout(Duration::from_secs(1), db.acquire()).await;
                        free.lock().unwrap().push(matches!(other, Ok(Ok(_))));
                        Json(json!([]))
                    }
                }
            }),
        );
    let url = serve(app).await;
    let catalog = ExternalSearchService::new(CatalogSettings {
        igdb_base_url: url.clone(),
        twitch_token_url: format!("{url}/token"),
        igdb_client_id: "id".into(),
        igdb_client_secret: "secret".into(),
        ..CatalogSettings::default()
    });
    let entries = execute_request(json!({"entries": [parsed("Uno"), parsed("Dos")]})).unwrap();

    let (response, completion) = execute(&db, Arc::new(catalog), user, entries).await;
    completion.await.unwrap();

    assert_eq!(response.created, 2);
    let free = free.lock().unwrap();
    assert!(
        !free.is_empty() && free.iter().all(|free| *free),
        "{free:?}"
    );
}

/// IGDB falso que solo conoce «Con portada».
async fn catalog() -> ExternalSearchService {
    let app = Router::new()
        .route(
            "/token",
            post(|| async { Json(json!({"access_token": "t", "expires_in": 7200})) }),
        )
        .route(
            "/games",
            post(|| async {
                Json(
                    json!([{"id": 7, "name": "Con portada", "cover": {"image_id": "abc"},
                             "genres": [{"name": "Puzzle"}]}]),
                )
            }),
        );
    let url = serve(app).await;
    ExternalSearchService::new(CatalogSettings {
        anilist_url: url.clone(),
        igdb_base_url: url.clone(),
        twitch_token_url: format!("{url}/token"),
        igdb_client_id: "id".into(),
        igdb_client_secret: "secret".into(),
        ..CatalogSettings::default()
    })
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn saving_an_import_keeps_existing_entries_and_reports_the_bad_ones() {
    let db = database().await;
    let user = new_user(&db).await;
    sqlx::query(
        "INSERT INTO entries (id, user_id, title, type, status, rating, notes)
         VALUES ($1, $2, 'Ya estaba', 'game', 'watching', 3, 'mis notas')",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .execute(&db)
    .await
    .unwrap();
    let mut duplicate = parsed("  YA ESTABA ");
    duplicate["rating"] = json!(10);
    let mut too_old = parsed("Demasiado antiguo");
    too_old["year"] = json!(1900);
    let mut with_data = parsed("Con portada");
    with_data["rating"] = json!(8);
    with_data["notes"] = json!("importada");
    let entries = execute_request(json!({"entries": [
        duplicate, too_old, with_data, parsed("Sin catálogo")
    ]}))
    .unwrap();

    let (response, completion) = execute(&db, Arc::new(catalog().await), user, entries).await;
    completion.await.unwrap();

    assert_eq!((response.created, response.skipped), (2, 1));
    assert_eq!(response.errors.len(), 1);
    assert_eq!(response.errors[0].title, "Demasiado antiguo");
    type Stored = (
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let rows: Vec<Stored> = sqlx::query_as(
        "SELECT title, rating::text, notes, cover_image, genres::text FROM entries
         WHERE user_id = $1 ORDER BY title",
    )
    .bind(user)
    .fetch_all(&db)
    .await
    .unwrap();
    let text = |value: &str| Some(value.to_owned());
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].0, "Con portada");
    assert_eq!((&rows[0].1, &rows[0].2), (&text("8.0"), &text("importada")));
    assert_eq!(
        rows[0].3,
        text("https://images.igdb.com/igdb/image/upload/t_cover_big/abc.jpg")
    );
    assert_eq!(rows[0].4, text(r#"["Puzzle"]"#));
    // Sin coincidencia en el catálogo no se inventa nada.
    assert_eq!(
        (&rows[1].0, &rows[1].3, &rows[1].4),
        (&"Sin catálogo".to_owned(), &None, &None)
    );
    assert_eq!(
        (&rows[2].1, &rows[2].2),
        (&text("3.0"), &text("mis notas")),
        "la existente no se sobrescribe"
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn movies_and_series_are_told_apart_by_type_and_year() {
    let db = database().await;
    let user = new_user(&db).await;
    let row = |title: &str, kind: &str, status: &str, year: Option<i32>| {
        json!({"title": title, "type": kind, "status": status, "year": year,
               "progress_total": 2.5, "confidence": 1})
    };
    let mut fargo = row("Fargo", "series", "completed", Some(2014));
    fargo["progress_total"] = json!(51);
    let entries = execute_request(json!({"entries": [
        row("Dune", "movie", "completed", Some(1984)),
        row("Dune", "movie", "watching", Some(2021)),
        row("DUNE", "movie", "completed", Some(1984)),
        // Sin año puede ser cualquiera de las dos: no se duplica.
        row("Dune", "movie", "completed", None),
        row("Fargo", "movie", "dropped", Some(1996)),
        fargo,
    ]}))
    .unwrap();

    let (response, completion) = execute(&db, Arc::new(catalog().await), user, entries).await;
    completion.await.unwrap();

    let errors: Vec<_> = response.errors.iter().map(|error| &error.error).collect();
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!((response.created, response.skipped), (4, 2));
    let rows: Vec<(String, i32, String, i32, i32)> = sqlx::query_as(
        "SELECT title, year, status::text, current_progress::int, progress_total::int
         FROM entries WHERE user_id = $1 ORDER BY title, year",
    )
    .bind(user)
    .fetch_all(&db)
    .await
    .unwrap();
    let row = |title: &str, year, status: &str, current, total| {
        (title.to_owned(), year, status.to_owned(), current, total)
    };
    assert_eq!(
        rows,
        [
            row("Dune", 1984, "completed", 1, 1),
            // Una película no se queda a medias: pasa a pendiente.
            row("Dune", 2021, "plan_to_watch", 0, 1),
            row("Fargo", 1996, "dropped", 0, 1),
            row("Fargo", 2014, "completed", 0, 51),
        ]
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_import_keeps_how_far_each_work_was() {
    let db = database().await;
    let user = new_user(&db).await;
    let row = |title: &str, kind: &str, current: Value, total: Value| {
        json!({"title": title, "type": kind, "status": "watching", "confidence": 1,
               "current_progress": current, "progress_total": total})
    };
    let entries = execute_request(json!({"entries": [
        row("A medias", "anime", json!(17), json!(24)),
        row("De más", "series", json!(30), json!(24)),
        row("Horas", "game", json!(42.5), json!(20)),
        row("Película", "movie", json!(1), json!(1)),
        row("Sin total", "manga", json!(110.5), Value::Null),
    ]}))
    .unwrap();

    let (response, completion) = execute(&db, Arc::new(catalog().await), user, entries).await;
    completion.await.unwrap();

    let errors: Vec<_> = response.errors.iter().map(|error| &error.error).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let rows: Vec<(String, f64)> = sqlx::query_as(
        "SELECT title, current_progress::float8 FROM entries WHERE user_id = $1 ORDER BY title",
    )
    .bind(user)
    .fetch_all(&db)
    .await
    .unwrap();
    let rows: Vec<_> = rows.iter().map(|(title, n)| (title.as_str(), *n)).collect();
    assert_eq!(
        rows,
        [
            ("A medias", 17.0),
            ("De más", 24.0),
            ("Horas", 42.5),
            // Pasa a pendiente, así que no consta como vista.
            ("Película", 0.0),
            ("Sin total", 110.0),
        ]
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn imports_are_saved_first_and_completed_one_at_a_time_across_accounts() {
    const PAUSE: Duration = Duration::from_millis(200);
    let db = database().await;
    // AniList falso que no contesta hasta que se abre la puerta y apunta cuándo le preguntan.
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    let calls: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let app = Router::new().route(
        "/",
        post({
            let (gate, calls) = (gate.clone(), calls.clone());
            move |Json(body): Json<Value>| {
                let (gate, calls) = (gate.clone(), calls.clone());
                async move {
                    calls.lock().unwrap().push(Instant::now());
                    gate.acquire().await.unwrap().forget();
                    Json(json!({"data": {"Page": {"media": [{
                        "title": {"english": body["variables"]["search"]},
                        "genres": ["Adventure"],
                    }]}}}))
                }
            }
        }),
    );
    let catalog = Arc::new(ExternalSearchService::new(CatalogSettings {
        anilist_url: serve(app).await,
        background_pause: PAUSE,
        ..CatalogSettings::default()
    }));
    let users = [new_user(&db).await, new_user(&db).await];
    let mut completions = Vec::new();
    for user in users {
        let rows: Vec<_> = (0..3)
            .map(|n| {
                json!({"title": format!("Serie {n} de {user}"), "type": "anime",
                       "status": "completed", "confidence": 1})
            })
            .collect();
        let entries = execute_request(json!({ "entries": rows })).unwrap();
        // Con el catálogo parado, la respuesta llega igual y todo queda guardado.
        let (response, completion) = tokio::time::timeout(
            Duration::from_secs(3),
            execute(&db, catalog.clone(), user, entries),
        )
        .await
        .expect("la importación no espera al catálogo");
        assert_eq!(response.created, 3);
        completions.push(completion);
    }
    tokio::time::sleep(PAUSE * 2).await;
    assert_eq!(calls.lock().unwrap().len(), 1, "de una en una entre todos");

    gate.add_permits(6);
    for completion in completions {
        completion.await.unwrap();
    }

    let calls = calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 6);
    // La primera espera a la puerta; desde la segunda se ve la pausa.
    for pair in calls[1..].windows(2) {
        assert!(pair[1] - pair[0] >= PAUSE, "{:?}", pair[1] - pair[0]);
    }
    let completed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM entries WHERE user_id = ANY($1) AND genres IS NOT NULL",
    )
    .bind(users.to_vec())
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(completed, 6);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn completing_an_import_does_not_overwrite_what_changed_meanwhile() {
    let db = database().await;
    let user = new_user(&db).await;
    // AniList falso que no contesta hasta que se abre la puerta.
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    let app = Router::new().route(
        "/",
        post({
            let gate = gate.clone();
            move |Json(body): Json<Value>| {
                let gate = gate.clone();
                async move {
                    gate.acquire().await.unwrap().forget();
                    Json(json!({"data": {"Page": {"media": [{
                        "title": {"english": body["variables"]["search"]},
                        "genres": ["Adventure"],
                        "coverImage": {"large": "https://example.com/catalogo.jpg"},
                    }]}}}))
                }
            }
        }),
    );
    let catalog = Arc::new(ExternalSearchService::new(CatalogSettings {
        anilist_url: serve(app).await,
        ..CatalogSettings::default()
    }));
    let rows: Vec<_> = ["Con portada propia", "Renombrada", "Intacta"]
        .map(|title| {
            json!({"title": title, "type": "anime", "status": "completed", "confidence": 1})
        })
        .to_vec();
    let entries = execute_request(json!({ "entries": rows })).unwrap();
    let (_, completion) = execute(&db, catalog, user, entries).await;

    for change in [
        "UPDATE entries SET cover_image = '/uploads/covers/propia.webp', genres = '[\"Mío\"]'
         WHERE user_id = $1 AND title = 'Con portada propia'",
        "UPDATE entries SET title = 'Otro nombre' WHERE user_id = $1 AND title = 'Renombrada'",
    ] {
        sqlx::query(change).bind(user).execute(&db).await.unwrap();
    }
    gate.add_permits(3);
    completion.await.unwrap();

    let rows: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT title, cover_image, genres::text FROM entries WHERE user_id = $1 ORDER BY title",
    )
    .bind(user)
    .fetch_all(&db)
    .await
    .unwrap();
    let row = |title: &str, cover: Option<&str>, genres: Option<&str>| {
        (
            title.to_owned(),
            cover.map(str::to_owned),
            genres.map(str::to_owned),
        )
    };
    assert_eq!(
        rows,
        [
            row(
                "Con portada propia",
                Some("/uploads/covers/propia.webp"),
                Some(r#"["Mío"]"#)
            ),
            row(
                "Intacta",
                Some("https://example.com/catalogo.jpg"),
                Some(r#"["Adventure"]"#)
            ),
            row("Otro nombre", None, None),
        ]
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_known_work_is_recognised_by_its_id_and_completed_without_searching_it() {
    let searches = Arc::new(Mutex::new(0));
    let counted = searches.clone();
    let app = Router::new().route(
        "/",
        post(move |Json(body): Json<Value>| {
            let counted = counted.clone();
            async move {
                if body["variables"]["ids"].is_null() {
                    *counted.lock().unwrap() += 1;
                }
                let work = |id: i64, year: i64| {
                    json!({"id": id, "idMal": id, "title": {"english": "Attack on Titan"},
                           "seasonYear": year, "episodes": 25, "genres": ["Action"],
                           "coverImage": {"large": format!("https://img.test/{id}.jpg")}})
                };
                Json(json!({"data": {"Page": {"media": [work(16498, 2013), work(7, 2013)]}}}))
            }
        }),
    );
    let catalog = Arc::new(ExternalSearchService::new(CatalogSettings {
        anilist_url: serve(app).await,
        ..CatalogSettings::default()
    }));
    let db = database().await;
    let user = new_user(&db).await;
    // La tenía con el título japonés; otra obra distinta comparte título y año.
    sqlx::query(
        "INSERT INTO entries (id, user_id, title, type, status, external_source, external_id)
         VALUES ($1, $2, 'Shingeki no Kyojin', 'anime', 'watching', 'anilist', '16498')",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .execute(&db)
    .await
    .unwrap();
    let row = |id: i64| {
        format!(
            "<anime><series_animedb_id>{id}</series_animedb_id><series_title>A</series_title>
             <my_status>Watching</my_status></anime>"
        )
    };
    let content = format!("<myanimelist>{}{}</myanimelist>", row(16498), row(7));
    let file = crate::import_file::read(&content).unwrap().unwrap();

    let parsed = parse_file(&db, &catalog, user, file).await.unwrap();
    assert_eq!(
        parsed.warnings,
        ["1 entradas ya existen en tu colección y serán omitidas"]
    );
    // Como lo devuelve la web.
    let body = json!({"entries": serde_json::to_value(&parsed.entries).unwrap()});
    let entries = execute_request(body).unwrap();
    let (response, completion) = execute(&db, catalog, user, entries).await;
    completion.await.unwrap();

    assert_eq!((response.created, response.skipped), (1, 1));
    let saved: (String, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT title, cover_image, external_id FROM entries
         WHERE user_id = $1 AND external_id = '7'",
    )
    .bind(user)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(
        saved,
        (
            "Attack on Titan".into(),
            Some("https://img.test/7.jpg".into()),
            Some("7".into())
        )
    );
    assert_eq!(*searches.lock().unwrap(), 0, "no se busca por el título");
}
