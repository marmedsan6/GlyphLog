//! Colección: alta, validación, edición, listado, portadas, progreso e historial.

use std::fs;

use super::*;

fn picture(format: image::ImageFormat) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(4, 4, image::Rgb([90; 3]))
        .write_to(&mut bytes, format)
        .unwrap();
    bytes.into_inner()
}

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

    assert!(body.get("code").is_none());
    for title in [Value::Null, json!(""), json!("   ")] {
        let (status, error) = api.put(&path, &user.token, json!({"title":title})).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(
            error["detail"]
                .as_str()
                .unwrap()
                .contains("El título no puede estar vacío")
        );
    }
    for body in [
        json!({"expected_updated_at": "ayer"}),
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
        json!({"entries": [], "total": 0, "page": 1, "limit": 15, "total_pages": 0,
            "status_counts":{"watching":0,"on_hold":0,"plan_to_watch":0,"completed":0,"dropped":0}})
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
        "?status=paused",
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
        json!({"new_value": 41, "status": "invalid"}),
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
        assert!(response.get("code").is_none());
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

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_uploaded_cover_path_is_only_accepted_from_its_owner() {
    let api = Api::start().await;
    let owner = api.session().await;
    let intruder = api.session().await;
    let fields = [("title", "Gris"), ("type", "game"), ("status", "watching")];
    let (status, entry) = api
        .upload(
            "/api/v1/entries/",
            &owner.token,
            &fields,
            "cover_image",
            &picture(image::ImageFormat::Png),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{entry}");
    let cover = entry["cover_image"].as_str().unwrap();
    let path = path_of(entry["id"].as_str().unwrap());

    let mut copy = fields.to_vec();
    copy.push(("cover_image_url", cover));
    let (status, body) = api.create(&intruder.token, &copy).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let other = path_of(&api.game(&intruder.token, "Celeste").await);
    let (status, body) = api
        .put(&other, &intruder.token, json!({"cover_image": cover}))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    // La web repite la ruta tras subirla, y su dueño puede usarla en otra entrada.
    let (status, body) = api
        .put(&path, &owner.token, json!({"cover_image": cover}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let second = [
        ("title", "Gris 2"),
        ("type", "game"),
        ("status", "watching"),
        ("cover_image_url", cover),
    ];
    let (status, body) = api.create(&owner.token, &second).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    fs::remove_file(stored(&entry["cover_image"])).unwrap();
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
    let png = picture(image::ImageFormat::Png);
    let mut too_big = png.clone();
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
        .upload(
            "/api/v1/entries/",
            &user.token,
            &fields,
            "cover_image",
            &png,
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{entry}");
    let first = stored(&entry["cover_image"]);
    assert!(first.starts_with("uploads/covers/") && first.ends_with(".webp"));
    // Lo publicado no es el archivo recibido, sino la imagen vuelta a codificar.
    assert!(image::load_from_memory(&fs::read(&first).unwrap()).is_ok());

    let cover = format!("{}/cover", path_of(entry["id"].as_str().unwrap()));
    let webp = &picture(image::ImageFormat::WebP);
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
    assert_ne!(first, second);
    assert_ne!(&fs::read(&second).unwrap(), webp);

    assert!(!fs::exists(first).unwrap());
    fs::remove_file(second).unwrap();
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn status_counts_ignore_only_status_and_activity_breaks_ties_by_id() {
    let api = Api::start().await;
    let user = api.session().await;
    let other = api.session().await;
    let mut ids = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    ids.sort();
    for (owner, id, title, kind, status, day) in [
        (user.id, ids[0], "Serie A", "anime", "watching", 2),
        (user.id, ids[1], "Serie B", "anime", "watching", 2),
        (user.id, ids[2], "Serie C", "anime", "watching", 1),
        (user.id, Uuid::new_v4(), "Serie D", "anime", "on_hold", 3),
        (user.id, Uuid::new_v4(), "Serie E", "manga", "completed", 2),
        (user.id, Uuid::new_v4(), "Otra", "anime", "dropped", 2),
        (other.id, Uuid::new_v4(), "Serie F", "anime", "watching", 2),
    ] {
        sqlx::query("INSERT INTO entries (user_id,id,title,type,status,updated_at,release_status)
            VALUES ($1,$2,$3,$4::entry_type,$5::entry_status,
                    '2026-01-01 00:00:00.123456Z'::timestamptz + make_interval(days => $6),'ongoing')")
            .bind(owner).bind(id).bind(title).bind(kind).bind(status).bind(day)
            .execute(&api.db).await.unwrap();
    }
    let base = "/api/v1/entries/?type=anime&search=SER_E&sort_by=updated_at&limit=1";
    for (i, id) in [ids[1], ids[0], ids[2]].iter().enumerate() {
        let path = format!("{base}&status=watching&page={}", i + 1);
        let (status, page) = api.get(&path, &user.token).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!(page["total"], 3);
        assert_eq!(page["total_pages"], 3);
        assert_eq!(
            page["status_counts"],
            json!({"watching":3,"on_hold":1,"dropped":0,"completed":0,"plan_to_watch":0})
        );
        let item = &page["entries"][0];
        assert_eq!(item["id"], json!(id));
        assert_eq!(item["release_status"], "ongoing");
        assert!(item["updated_at"].as_str().unwrap().ends_with(".123456Z"));
    }
    let (_, empty) = api
        .get(&format!("{base}&status=completed"), &user.token)
        .await;
    assert_eq!(empty["total_pages"], 0);
    assert_eq!(empty["status_counts"]["watching"], 3);
    assert_eq!(api.get(base, &user.token).await.1["total"], 4);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn concurrent_edits_only_commit_the_winner_and_its_event() {
    let api = Api::start().await;
    let user = api.session().await;
    let id = Uuid::parse_str(&api.game(&user.token, "Hades").await).unwrap();
    let path = path_of(&id.to_string());
    sqlx::query("UPDATE entries SET updated_at='2026-01-01T10:00:00.123456Z', status='plan_to_watch' WHERE id=$1")
        .bind(id).execute(&api.db).await.unwrap();
    let (_, before) = api.get(&path, &user.token).await;
    let change = |value| json!({"current_progress":value, "notes":format!("Cambio {value}"), "expected_updated_at":before["updated_at"]});
    let (status, error) = api
        .put(
            &path,
            &user.token,
            json!({"current_progress":3,"expected_updated_at":"2026-01-01T10:00:00.123455Z"}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(error["code"], "entry_modified");
    assert_eq!(count(&api.db, EVENTS_OF, id).await, 0);

    let (first, second) = tokio::join!(
        api.put(&path, &user.token, change(1)),
        api.put(&path, &user.token, change(2))
    );
    let (winner, loser) = if first.0 == StatusCode::OK {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(winner.0, StatusCode::OK, "{}", winner.1);
    assert_eq!(loser.0, StatusCode::CONFLICT, "{}", loser.1);
    assert_eq!(loser.1["code"], "entry_modified");
    assert!(loser.1["detail"].as_str().unwrap().contains("ha cambiado"));
    assert_eq!(winner.1["status"], "watching");
    assert_eq!(api.get(&path, &user.token).await.1, winner.1);
    assert_eq!(count(&api.db, EVENTS_OF, id).await, 1);

    api.game(&user.token, "Otra").await;
    let (status, _) = api
        .put(
            &path,
            &user.token,
            json!({"title":"Otra","current_progress":6}),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(count(&api.db, EVENTS_OF, id).await, 1);
    assert_eq!(api.get(&path, &user.token).await.1, winner.1);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn undo_restores_status_and_progress_and_preserves_the_token_source() {
    let api = Api::start().await;
    let user = api.session().await;
    let (_, assistant) = api
        .post(
            "/api/v1/devices/assistant",
            &user.token,
            json!({"device_name":"CLI"}),
        )
        .await;
    let assistant = assistant["device_token"].as_str().unwrap();
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO entries (id,user_id,title,type,status,progress_unit,current_progress,progress_total,release_status)
        VALUES ($1,$2,'Último capítulo','manga','on_hold','chapters',9,10,'finished')")
        .bind(id).bind(user.id).execute(&api.db).await.unwrap();
    let path = path_of(&id.to_string());
    let (status, done) = api
        .put(&path, assistant, json!({"current_progress":10}))
        .await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(done["status"], "completed");
    assert_eq!(done["has_history"], true);
    let (_,undo) = api.put(&path,&user.token,json!({"current_progress":9,"status":"on_hold","expected_updated_at":done["updated_at"]})).await;
    assert_eq!(undo["status"], "on_hold");
    assert_eq!(number(&undo["current_progress"]), 9.0);
    let (_, same) = api
        .put(&path, &user.token, json!({"current_progress":9}))
        .await;
    assert_eq!(same, undo);
    let (_, history) = api
        .get(&format!("{path}/progress/history"), &user.token)
        .await;
    let events = history["events"].as_array().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["event_type"], "update");
    assert_eq!(events[0]["source"], "web");
    assert_eq!(events[0]["delta"], -1.0);
    assert_eq!(events[1]["source"], "assistant");
    let (_, explicit) = api
        .put(
            &path,
            &user.token,
            json!({"current_progress":10,"status":"dropped"}),
        )
        .await;
    assert_eq!(explicit["status"], "dropped");
    let (_, reset) = api
        .post(
            &format!("{path}/progress/reset"),
            &user.token,
            json!({"new_type":"anime"}),
        )
        .await;
    assert_eq!(reset["type"], "anime");
    assert!(reset["release_status"].is_null());
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn games_can_exceed_estimates_and_progress_rules_apply_to_companion_and_chat() {
    let api = Api::start().await;
    let user = api.session().await;
    let (_, companion) = api.companion(&user).await;
    let id = api.game(&user.token, "Tunic").await;
    let path = path_of(&id);
    let progress = format!("{path}/progress");
    let (status, game) = api
        .put(
            &path,
            &user.token,
            json!({"status":"on_hold","current_progress":5.1,"progress_total":5}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{game}");
    assert_eq!(game["status"], "on_hold");
    assert!(game["release_status"].is_null());
    let (_, same) = api
        .put(&path, &user.token, json!({"current_progress":5.1}))
        .await;
    assert_eq!(game, same);
    let (status, game) = api
        .post(&progress, &companion, json!({"new_value":6.5}))
        .await;
    assert_eq!(status, StatusCode::OK, "{game}");
    assert_eq!(game["status"], "watching");
    assert_eq!(game["current_progress"], 6.5);
    let (_, history) = api.get(&format!("{progress}/history"), &user.token).await;
    assert_eq!(history["events"][0]["source"], "browser_extension");
    assert_eq!(history["events"].as_array().unwrap().len(), 2);
    let (_, game) = api
        .post(
            &progress,
            &companion,
            json!({"new_value":5,"mark_completed":true,"status":"on_hold"}),
        )
        .await;
    assert_eq!(game["status"], "on_hold");
    let mut tx = api.db.begin().await.unwrap();
    for (args, expected) in [
        (json!({"entry_id":id,"current_progress":4}), "on_hold"),
        (json!({"entry_id":id,"current_progress":5}), "watching"),
        (
            json!({"entry_id":id,"current_progress":7,"status":"plan_to_watch"}),
            "plan_to_watch",
        ),
    ] {
        let (_, entry) = crate::glyphai_tools::apply(
            &mut tx,
            user.id,
            crate::glyphai_proposals::Action::Update,
            &args,
        )
        .await
        .unwrap();
        assert_eq!(entry.status.as_str(), expected);
    }
    tx.rollback().await.unwrap();
}

use crate::{
    auth::JwtVerifier,
    collection::EntryUpdate,
    collection_service, entry_service,
    external_search::{CatalogSettings, ExternalSearchService},
    progress::ProgressUpdate,
};

fn catalog_at(url: String) -> ExternalSearchService {
    ExternalSearchService::new(CatalogSettings {
        anilist_url: url,
        igdb_base_url: String::new(),
        twitch_token_url: String::new(),
        igdb_client_id: String::new(),
        igdb_client_secret: String::new(),
        ..CatalogSettings::default()
    })
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn release_refresh_works_for_both_writes_and_survives_outages() {
    use axum::routing::post;
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };

    let hits = Arc::new(AtomicUsize::new(0));
    let calls = hits.clone();
    let url = serve(Router::new().route(
        "/",
        post(move |Json(body): Json<Value>| {
            calls.fetch_add(1, Ordering::Relaxed);
            async move {
                assert_eq!(body["variables"]["type"], "ANIME");
                let status = match body["variables"]["id"].as_i64().unwrap() {
                    1 => "RELEASING",
                    2 => "FINISHED",
                    3 => return (StatusCode::SERVICE_UNAVAILABLE, Json(Value::Null)),
                    4 => {
                        tokio::time::sleep(Duration::from_secs(8)).await;
                        "FINISHED"
                    }
                    _ => panic!("Consulta inesperada"),
                };
                (
                    StatusCode::OK,
                    Json(json!({"data":{"Media":{"status":status}}})),
                )
            }
        }),
    ))
    .await;
    let catalog = catalog_at(url);
    let api = Api::start().await;
    let user = api.session().await;
    let jwt = JwtVerifier::new(KEY, Algorithm::HS256);
    for (external, stored, expected, completed) in [
        (Some("1"), None, Some("ongoing"), false),
        (Some("2"), Some("ongoing"), Some("finished"), true),
        (Some("3"), None, None, false),
        (Some("4"), Some("ongoing"), Some("ongoing"), false),
        (None, None, None, false),
        (Some("5"), Some("finished"), Some("finished"), true),
    ] {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO entries (id,user_id,title,type,status,progress_unit,current_progress,progress_total,external_source,external_id,release_status)
            VALUES ($1,$2,$3,'anime','watching','episodes',11,12,$4,$5,$6)")
            .bind(id).bind(user.id).bind(id.to_string()).bind(external.map(|_| "anilist")).bind(external).bind(stored)
            .execute(&api.db).await.unwrap();
        let start = Instant::now();
        let entry = if matches!(external, Some("1" | "4" | "5")) {
            let update = ProgressUpdate::parse(json!({"new_value":12})).unwrap();
            entry_service::update_progress(&api.db, &jwt, &user.token, Ok((id, update)), &catalog)
                .await
                .unwrap()
        } else {
            let update = EntryUpdate::parse(json!({"current_progress":12})).unwrap();
            collection_service::update_entry(&api.db, &jwt, &user.token, Ok((id, update)), &catalog)
                .await
                .unwrap()
        };
        assert!(start.elapsed() < Duration::from_secs(4));
        let body = serde_json::to_value(entry).unwrap();
        assert_eq!(body["release_status"], json!(expected));
        assert_eq!(
            body["status"],
            if completed { "completed" } else { "watching" }
        );
        assert_eq!(body["current_progress"], 12.0);
        assert_eq!(count(&api.db, EVENTS_OF, id).await, 1);
        let path = path_of(&id.to_string());
        let (status, _) = api
            .put(&path, &user.token, json!({"current_progress":10.5}))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(count(&api.db, EVENTS_OF, id).await, 1);
        let (status, _) = api
            .post(
                &format!("{path}/progress"),
                &user.token,
                json!({"new_value":13}),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    assert_eq!(hits.load(Ordering::Relaxed), 4);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn enrichment_matches_the_work_and_does_not_touch_activity() {
    use crate::{entry_repository, external_search::StoredCatalogFields};
    use axum::routing::post;
    let catalog = catalog_at(serve(Router::new().route("/",post(||async {
        Json(json!({"data":{"Page":{"media":[{"id":123,"title":{"romaji":"Serie"},"status":"CANCELLED","genres":["Drama"]}]}}}))
    }))).await);
    let api = Api::start().await;
    let user = api.session().await;
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO entries (id,user_id,title,type,status,progress_unit,current_progress,external_source,external_id)
        VALUES ($1,$2,'Serie','anime','plan_to_watch','episodes',0,'anilist','123')")
        .bind(id).bind(user.id).execute(&api.db).await.unwrap();
    let path = path_of(&id.to_string());
    let (_, before) = api.get(&path, &user.token).await;
    let enrich = || async {
        let update = catalog
            .enrichment(
                "Serie",
                entry_repository::EntryType::Anime,
                false,
                StoredCatalogFields {
                    season: false,
                    external_ref: true,
                    year: None,
                },
            )
            .await
            .unwrap();
        let mut db = api.db.acquire().await.unwrap();
        let searched = ("Serie", entry_repository::EntryType::Anime);
        entry_repository::enrich_owned(&mut db, user.id, id, searched, update)
            .await
            .unwrap();
    };
    enrich().await;
    let (_, after) = api.get(&path, &user.token).await;
    assert_eq!(after["updated_at"], before["updated_at"]);
    assert_eq!(after["release_status"], "finished");
    assert_eq!(after["genres"], json!(["Drama"]));
    let (status, changed) = api
        .put(
            &path,
            &user.token,
            json!({"type":"manga","expected_updated_at":before["updated_at"]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert!(changed["release_status"].is_null());
    enrich().await;
    assert!(api.get(&path, &user.token).await.1["release_status"].is_null());
    let (_, unknown) = api
        .post(
            &format!("{path}/progress"),
            &user.token,
            json!({"new_value":1,"mark_completed":true}),
        )
        .await;
    assert_eq!(unknown["status"], "watching");
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn la_portada_por_texto_solo_admite_las_direcciones_que_escribe_la_app() {
    let api = Api::start().await;
    let user = api.session().await;
    let id = api.game(&user.token, "Portadas").await;
    let path = path_of(&id);
    for cover in [
        "javascript:alert(1)",
        "data:text/html,<script>alert(1)</script>",
        "portada.jpg",
        "https://example.com/x.png\" data-x=\"1",
        "/uploads/covers/../x\nFALSA-LINEA",
    ] {
        let (status, body) = api
            .put(&path, &user.token, json!({"cover_image": cover}))
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{cover} {body}");
    }
    let (status, body) = api
        .create(
            &user.token,
            &[
                ("title", "Mala"),
                ("type", "game"),
                ("status", "watching"),
                ("cover_image_url", "javascript:alert(1)"),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    // Lo que escriben los catálogos, Simkl y la extensión.
    for cover in [
        "https://s4.anilist.co/file/anilistcdn/media/anime/cover/large/bx1.jpg",
        "https://images.igdb.com/igdb/image/upload/t_cover_big/co1.jpg",
        "http://example.com/c.jpg",
        "/api/v1/external/images/shows/1/0123456789abcdef/poster.webp",
    ] {
        let (status, body) = api
            .put(&path, &user.token, json!({"cover_image": cover}))
            .await;
        assert_eq!(status, StatusCode::OK, "{cover} {body}");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn las_entradas_fuera_de_rango_dan_422_y_no_500() {
    let api = Api::start().await;
    let user = api.session().await;
    let id = api.game(&user.token, "Rango").await;
    let path = path_of(&id);
    for url in [
        "/api/v1/entries/?page=99999999999999999999&limit=100",
        "/api/v1/ai/conversations?page=99999999999999999999",
        "/api/v1/entries/?search=%00",
    ] {
        let (status, body) = api.get(url, &user.token).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{url} {body}");
    }
    let (status, body) = api
        .create(
            &user.token,
            &[
                ("title", "nu\0lo"),
                ("type", "game"),
                ("status", "watching"),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    let many: Vec<_> = (0..31).map(|i| format!("genero {i}")).collect();
    for genres in [json!(many), json!(["g".repeat(51)]), json!(["a\0b"])] {
        let (status, body) = api.put(&path, &user.token, json!({"genres": genres})).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    let (status, body) = api
        .put(&path, &user.token, json!({"genres": &many[..30]}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn creations_over_the_catalog_limit_wait_their_turn() {
    use axum::routing::post;
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };

    // AniList falso que no contesta hasta que se abre la puerta.
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    let calls = Arc::new(AtomicUsize::new(0));
    let app = Router::new().route(
        "/",
        post({
            let (gate, calls) = (gate.clone(), calls.clone());
            move |Json(body): Json<Value>| {
                let (gate, calls) = (gate.clone(), calls.clone());
                async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    gate.acquire().await.unwrap().forget();
                    Json(json!({"data": {"Page": {"media": [{
                        "title": {"english": body["variables"]["search"]},
                        "genres": ["Drama"],
                    }]}}}))
                }
            }
        }),
    );
    let catalog = Arc::new(catalog_at(serve(app).await));
    let api = Api::start().await;
    let user = api.session().await;
    let jwt = JwtVerifier::new(KEY, Algorithm::HS256);
    let uploads = crate::rate_limit::RateLimiter::new("20/minute", "20/minute");
    let limit = crate::rate_limit::RateLimiter::new("1/minute", "1/minute");
    for title in ["Primera", "Segunda", "Tercera"] {
        let fields = [("title", title), ("type", "anime"), ("status", "watching")]
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .into_iter()
            .collect();
        collection_service::create_entry(
            &api.db,
            &jwt,
            &uploads,
            &limit,
            &user.token,
            crate::collection::EntryCreate::parse(fields).map(|data| (data, None)),
            catalog.clone(),
        )
        .await
        .unwrap();
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    // La primera va directa; las otras dos comparten una sola tarea en segundo plano.
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    gate.add_permits(3);
    let completed = || {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM entries WHERE user_id = $1 AND genres IS NOT NULL",
        )
        .bind(user.id)
        .fetch_one(&api.db)
    };
    tokio::time::timeout(Duration::from_secs(5), async {
        while completed().await.unwrap() < 3 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("las tres se acaban completando");
}
