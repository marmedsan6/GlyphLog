//! Colección: alta, validación, edición, listado, portadas, progreso e historial.

use std::fs;

use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nportada de prueba";

async fn count(db: &PgPool, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(db)
        .await
        .unwrap()
}

const ENTRIES_OF: &str = "SELECT count(*) FROM entries WHERE user_id = $1";
const EVENTS_OF: &str = "SELECT count(*) FROM progress_events WHERE entry_id = $1";

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        .unwrap_or_else(|| panic!("no es un número: {value}"))
}

fn path_of(id: &str) -> String {
    format!("/api/v1/entries/{id}")
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn creating_an_entry_stores_every_field_for_the_session_user() {
    let api = Api::start().await;
    let user = api.session().await;
    let other = api.session().await;
    let (status, entry) = api
        .create(
            &user.token,
            &[
                ("title", "  Outer Wilds  "),
                ("type", "game"),
                ("status", "completed"),
                ("rating", "10"),
                ("year", "2019"),
                ("notes", "  Sin spoilers  "),
                ("progress_total", "22.5"),
                ("cover_image_url", "https://example.com/c.jpg"),
                // El propietario sale de la sesión, nunca del formulario.
                ("user_id", &other.id.to_string()),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{entry}");
    assert_eq!(entry["title"], "Outer Wilds");
    assert_eq!(entry["status"], "completed");
    assert_eq!(number(&entry["rating"]), 10.0);
    assert_eq!(entry["year"], 2019);
    assert_eq!(entry["notes"], "Sin spoilers");
    assert_eq!(entry["progress_unit"], "hours");
    assert_eq!(number(&entry["progress_total"]), 22.5);
    assert_eq!(number(&entry["current_progress"]), 0.0);
    assert_eq!(entry["cover_image"], "https://example.com/c.jpg");
    assert_eq!(entry["user_id"], user.id.to_string());
    assert_eq!(count(&api.db, ENTRIES_OF, user.id).await, 1);
    assert_eq!(count(&api.db, ENTRIES_OF, other.id).await, 0);

    let (status, body) = api
        .create(
            &user.token,
            &[
                ("title", "Outer Wilds"),
                ("type", "game"),
                ("status", "dropped"),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    let (status, entry) = api
        .create(
            &user.token,
            &[
                ("title", &"ñ".repeat(500)),
                ("type", "game"),
                ("status", "plan_to_watch"),
                ("rating", "1"),
                ("year", "1950"),
                ("notes", &"n".repeat(5000)),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{entry}");
    for key in ["cover_image", "progress_total", "genres", "season"] {
        assert!(entry[key].is_null(), "{key}: {entry}");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn invalid_entries_are_rejected_without_writing_anything() {
    let api = Api::start().await;
    let user = api.session().await;
    let long_title = "a".repeat(501);
    let long_notes = "n".repeat(5001);
    let valid = [("title", "Nueva"), ("type", "game"), ("status", "watching")];
    for (field, value) in [
        ("title", ""),
        ("title", "   "),
        ("title", long_title.as_str()),
        ("type", "book"),
        ("type", ""),
        ("status", "paused"),
        ("status", ""),
        ("rating", "0"),
        ("rating", "11"),
        ("year", "1949"),
        ("year", "2101"),
        ("notes", long_notes.as_str()),
        ("progress_total", "-1"),
        ("progress_unit", "minutes"),
        ("progress_unit", "percentage"),
        ("progress_unit", "episodes"),
    ] {
        let mut fields: Vec<_> = valid
            .into_iter()
            .filter(|(name, _)| *name != field)
            .collect();
        fields.push((field, value));
        let (status, body) = api.create(&user.token, &fields).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{field}={value:.20} {body}"
        );
    }
    // Sin título.
    let (status, _) = api.create(&user.token, &valid[1..]).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // Cada tipo tiene una unidad fija y solo las horas admiten decimales.
    for (kind, unit, total) in [
        ("anime", "chapters", "12"),
        ("manga", "volumes", "12"),
        ("manga", "episodes", "12"),
        ("anime", "episodes", "12.5"),
        ("manga", "chapters", "1.5"),
    ] {
        let (status, body) = api
            .create(
                &user.token,
                &[
                    ("title", "Nueva"),
                    ("type", kind),
                    ("status", "watching"),
                    ("progress_unit", unit),
                    ("progress_total", total),
                ],
            )
            .await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{kind} {unit} {total} {body}"
        );
    }
    assert_eq!(count(&api.db, ENTRIES_OF, user.id).await, 0);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn updating_changes_only_what_is_sent_and_null_clears_it() {
    let api = Api::start().await;
    let user = api.session().await;
    let (_, entry) = api
        .create(
            &user.token,
            &[
                ("title", "Tunic"),
                ("type", "game"),
                ("status", "watching"),
                ("rating", "8"),
                ("year", "2022"),
                ("notes", "Zorro"),
                ("cover_image_url", "https://example.com/c.jpg"),
            ],
        )
        .await;
    let path = path_of(entry["id"].as_str().unwrap());

    let (status, updated) = api
        .put(&path, &user.token, json!({"status": "completed"}))
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["status"], "completed");
    for key in ["title", "rating", "year", "notes", "cover_image"] {
        assert_eq!(updated[key], entry[key], "{key}");
    }

    api.game(&user.token, "Ocupado").await;
    let (status, body) = api
        .put(&path, &user.token, json!({"title": "Ocupado"}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    for body in [
        json!({"title": ""}),
        json!({"title": "   "}),
        json!({"title": "a".repeat(501)}),
        json!({"rating": 0}),
        json!({"rating": 11}),
        json!({"year": 1800}),
        json!({"notes": "n".repeat(5001)}),
        json!({"cover_image": "c".repeat(501)}),
        json!({"type": "book"}),
        json!({"type": null}),
        json!({"status": "paused"}),
        json!({"status": null}),
        json!({"progress_total": -1}),
    ] {
        let (status, response) = api.put(&path, &user.token, body.clone()).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{body:.60} {response}"
        );
    }
    assert_eq!(api.get(&path, &user.token).await.1["title"], "Tunic");

    let (status, cleared) = api
        .put(
            &path,
            &user.token,
            json!({"rating": null, "year": null, "notes": null, "cover_image": null}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    for key in ["rating", "year", "notes", "cover_image"] {
        assert!(cleared[key].is_null(), "{key}");
    }
    assert_eq!(cleared["title"], "Tunic");

    let missing = path_of(SOME_ID);
    let (status, _) = api.put(&missing, &user.token, json!({"rating": 5})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn deleting_removes_the_entry_and_its_history_once() {
    let api = Api::start().await;
    let user = api.session().await;
    let id = api.game(&user.token, "Inside").await;
    let kept = api.game(&user.token, "Limbo").await;
    api.post(
        &format!("{}/progress", path_of(&id)),
        &user.token,
        json!({"new_value": 1}),
    )
    .await;
    let entry = Uuid::parse_str(&id).unwrap();
    assert_eq!(count(&api.db, EVENTS_OF, entry).await, 1);

    let (status, body) = api.delete(&path_of(&id), &user.token).await;
    assert_eq!((status, body), (StatusCode::NO_CONTENT, Value::Null));
    assert_eq!(count(&api.db, EVENTS_OF, entry).await, 0);
    let (status, _) = api.delete(&path_of(&id), &user.token).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api.get(&path_of(&id), &user.token).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api.get(&path_of(&kept), &user.token).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn the_list_filters_searches_sorts_and_paginates() {
    let api = Api::start().await;
    let user = api.session().await;
    let list = |query: &str| {
        let path = format!("/api/v1/entries/{query}");
        let token = user.token.clone();
        let api = &api;
        async move { api.get(&path, &token).await }
    };
    let titles = |page: &Value| -> Vec<String> {
        page["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["title"].as_str().unwrap().to_owned())
            .collect()
    };

    let (status, empty) = list("").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        empty,
        json!({"entries": [], "total": 0, "page": 1, "limit": 15, "total_pages": 0})
    );

    // Las fechas fijan el orden por defecto: «Cuphead» es la más reciente.
    for (title, kind, rating, days_ago) in [
        ("Akira", "manga", Some(7), 3),
        ("bleach", "anime", Some(9), 2),
        ("Cuphead", "game", None, 1),
    ] {
        sqlx::query(
            "INSERT INTO entries (id, user_id, title, type, status, rating, created_at)
             VALUES ($1, $2, $3, $4::entry_type, 'watching', $5,
                     now() - make_interval(days => $6))",
        )
        .bind(Uuid::new_v4())
        .bind(user.id)
        .bind(title)
        .bind(kind)
        .bind(rating)
        .bind(days_ago)
        .execute(&api.db)
        .await
        .unwrap();
    }

    let (_, page) = list("").await;
    assert_eq!(titles(&page), ["Cuphead", "bleach", "Akira"]);
    assert_eq!(page["total"], 3);
    assert!(page["entries"][0].get("user_id").is_none());
    for (query, expected) in [
        ("?sort_order=asc", vec!["Akira", "bleach", "Cuphead"]),
        (
            "?sort_by=title&sort_order=asc",
            vec!["Akira", "bleach", "Cuphead"],
        ),
        ("?sort_by=title", vec!["Cuphead", "bleach", "Akira"]),
        // Sin nota va al final en los dos sentidos.
        ("?sort_by=rating", vec!["bleach", "Akira", "Cuphead"]),
        (
            "?sort_by=rating&sort_order=asc",
            vec!["Akira", "bleach", "Cuphead"],
        ),
        ("?type=anime", vec!["bleach"]),
        ("?search=BLEA", vec!["bleach"]),
        ("?search=zzz", vec![]),
        ("?type=game&search=akira", vec![]),
    ] {
        let (status, page) = list(query).await;
        assert_eq!(status, StatusCode::OK, "{query}");
        assert_eq!(titles(&page), expected, "{query}");
        assert_eq!(page["total"], expected.len(), "{query}");
    }

    let (_, page) = list("?limit=2&page=2").await;
    assert_eq!(titles(&page), ["Akira"]);
    assert_eq!(page["total"], 3);
    assert_eq!(page["total_pages"], 2);
    assert_eq!(page["page"], 2);
    assert_eq!(page["limit"], 2);

    for query in [
        "?type=book",
        "?page=0",
        "?page=uno",
        "?limit=0",
        "?limit=101",
        "?sort_by=year",
        "?sort_order=random",
    ] {
        let (status, body) = list(query).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query} {body}");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn progress_is_validated_recorded_and_completes_only_at_the_total() {
    let api = Api::start().await;
    let user = api.session().await;
    let (_, entry) = api
        .create(
            &user.token,
            &[
                ("title", "Hollow Knight"),
                ("type", "game"),
                ("status", "watching"),
                ("progress_total", "40"),
            ],
        )
        .await;
    let id = entry["id"].as_str().unwrap().to_owned();
    let progress = format!("{}/progress", path_of(&id));
    let history = format!("{progress}/history");
    let update = |body: Value| api.post(&progress, &user.token, body);

    // Marcar como completada sin llegar al total no cambia el estado.
    let (status, entry) = update(json!({"new_value": 12.5, "mark_completed": true})).await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(number(&entry["current_progress"]), 12.5);
    assert_eq!(entry["status"], "watching");
    assert_eq!(entry["has_history"], true);
    // Bajar el progreso es válido.
    let (status, entry) = update(json!({"new_value": 10})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(number(&entry["current_progress"]), 10.0);

    for body in [
        json!({"new_value": 41}),
        json!({"new_value": -1}),
        json!({"new_value": 1.234}),
        json!({}),
    ] {
        let (status, response) = update(body.clone()).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{body} {response}"
        );
    }
    let entry_id = Uuid::parse_str(&id).unwrap();
    assert_eq!(count(&api.db, EVENTS_OF, entry_id).await, 2);

    let (_, entry) = update(json!({"new_value": 40})).await;
    assert_eq!(
        entry["status"], "watching",
        "sin mark_completed no completa"
    );
    let (_, entry) = update(json!({"new_value": 40, "mark_completed": true, "note": "Fin"})).await;
    assert_eq!(entry["status"], "completed");

    let (status, page) = api.get(&history, &user.token).await;
    assert_eq!(status, StatusCode::OK);
    let events = page["events"].as_array().unwrap();
    assert_eq!(events.len(), 4);
    assert_eq!(page["has_more"], false);
    assert!(page["next_cursor"].is_null());
    // El más reciente primero, con el valor anterior y la diferencia.
    assert_eq!(events[0]["note"], "Fin");
    assert_eq!(events[0]["source"], "web");
    assert_eq!(number(&events[2]["previous_value"]), 12.5);
    assert_eq!(number(&events[2]["current_value"]), 10.0);
    assert_eq!(number(&events[2]["delta"]), -2.5);

    let mut seen = Vec::new();
    let mut query = "?limit=3".to_owned();
    loop {
        let (status, page) = api.get(&format!("{history}{query}"), &user.token).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        seen.extend(
            page["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|event| event["id"].clone()),
        );
        let Some(cursor) = page["next_cursor"].as_str() else {
            assert_eq!(page["has_more"], false);
            break;
        };
        assert_eq!(page["has_more"], true);
        query = format!("?limit=3&cursor={}", cursor.replace('+', "%2B"));
    }
    let all: Vec<_> = events.iter().map(|event| event["id"].clone()).collect();
    assert_eq!(seen, all);

    for query in ["?cursor=ayer", "?limit=0", "?limit=101"] {
        let (status, body) = api.get(&format!("{history}{query}"), &user.token).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query} {body}");
    }
    let missing = format!("{}/progress", path_of(SOME_ID));
    let (status, _) = api
        .post(&missing, &user.token, json!({"new_value": 1}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api.get(&format!("{missing}/history"), &user.token).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Una entrada antigua sin unidad no admite progreso.
    let legacy = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO entries (id, user_id, title, type, status)
         VALUES ($1, $2, 'Antigua', 'anime', 'watching')",
    )
    .bind(legacy)
    .bind(user.id)
    .execute(&api.db)
    .await
    .unwrap();
    let (status, body) = api
        .post(
            &format!("{}/progress", path_of(&legacy.to_string())),
            &user.token,
            json!({"new_value": 1}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(count(&api.db, EVENTS_OF, legacy).await, 0);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn type_and_unit_are_locked_by_history_until_a_reset_that_keeps_it() {
    let api = Api::start().await;
    let user = api.session().await;
    let id = api.game(&user.token, "Persona").await;
    let path = path_of(&id);

    // Sin historial, cambiar de tipo deriva la unidad nueva.
    let (status, body) = api
        .put(&path, &user.token, json!({"progress_unit": "episodes"}))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, entry) = api.put(&path, &user.token, json!({"type": "anime"})).await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(entry["progress_unit"], "episodes");

    let (status, _) = api
        .put(
            &path,
            &user.token,
            json!({"progress_total": 26, "current_progress": 27}),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    api.put(&path, &user.token, json!({"progress_total": 26}))
        .await;
    let (status, _) = api
        .post(
            &format!("{path}/progress"),
            &user.token,
            json!({"new_value": 5}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    // El total nuevo tampoco puede quedar por debajo de lo ya visto.
    for body in [
        json!({"progress_total": 4}),
        json!({"current_progress": 27}),
    ] {
        let (status, response) = api.put(&path, &user.token, body.clone()).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{body} {response}"
        );
    }

    for body in [
        json!({"type": "manga"}),
        json!({"progress_unit": "chapters"}),
    ] {
        let (status, response) = api.put(&path, &user.token, body.clone()).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body} {response}");
    }

    let reset = format!("{path}/progress/reset");
    let (status, _) = api
        .post(&reset, &user.token, json!({"new_type": "book"}))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        number(&api.get(&path, &user.token).await.1["current_progress"]),
        5.0
    );

    let (status, entry) = api
        .post(
            &reset,
            &user.token,
            json!({"new_type": "manga", "new_progress_total": 100, "reason": "Era el manga"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(entry["type"], "manga");
    assert_eq!(entry["progress_unit"], "chapters");
    assert_eq!(number(&entry["progress_total"]), 100.0);
    assert_eq!(number(&entry["current_progress"]), 0.0);
    let (_, page) = api
        .get(&format!("{path}/progress/history"), &user.token)
        .await;
    let events = page["events"].as_array().unwrap();
    assert_eq!(events.len(), 2, "el historial anterior se conserva");
    assert_eq!(events[0]["event_type"], "reset");
    assert_eq!(events[0]["note"], "Reinicio del seguimiento: Era el manga");
    assert_eq!(number(&events[0]["previous_value"]), 5.0);
    assert_eq!(events[1]["unit"], "episodes");

    let missing = format!("{}/progress/reset", path_of(SOME_ID));
    let (status, _) = api.post(&missing, &user.token, json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Las portadas se escriben en `uploads/covers` del directorio de las pruebas.
fn stored(url: &Value) -> String {
    url.as_str().unwrap().trim_start_matches('/').to_owned()
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn covers_are_checked_by_content_and_size_and_only_by_the_owner() {
    let api = Api::start().await;
    let user = api.session().await;
    let intruder = api.session().await;
    let fields = [("title", "Gris"), ("type", "game"), ("status", "watching")];
    let mut too_big = PNG.to_vec();
    too_big.resize(5 * 1024 * 1024 + 1, 0);

    // El nombre y el tipo declarados dicen PNG; manda el contenido.
    for content in [&b"<script>alert(1)</script>"[..], &too_big] {
        let (status, body) = api
            .upload(
                "/api/v1/entries/",
                &user.token,
                &fields,
                "cover_image",
                content,
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    assert_eq!(count(&api.db, ENTRIES_OF, user.id).await, 0);

    let (status, entry) = api
        .upload("/api/v1/entries/", &user.token, &fields, "cover_image", PNG)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{entry}");
    let first = stored(&entry["cover_image"]);
    assert!(first.starts_with("uploads/covers/") && first.ends_with(".png"));
    assert_eq!(fs::read(&first).unwrap(), PNG);

    let cover = format!("{}/cover", path_of(entry["id"].as_str().unwrap()));
    let webp = b"RIFF\x00\x00\x00\x00WEBPprueba";
    let (status, _) = api
        .upload(&cover, &intruder.token, &[], "cover_image", webp)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let missing = format!("{}/cover", path_of(SOME_ID));
    let (status, _) = api
        .upload(&missing, &user.token, &[], "cover_image", webp)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api
        .upload(&cover, &user.token, &[], "cover_image", b"no es una imagen")
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = api.post(&cover, &user.token, json!({})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, updated) = api
        .upload(&cover, &user.token, &[], "cover_image", webp)
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let second = stored(&updated["cover_image"]);
    assert!(second.ends_with(".webp"));
    assert_eq!(fs::read(&second).unwrap(), webp);

    for file in [first, second] {
        fs::remove_file(file).unwrap();
    }
}
