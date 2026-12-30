//! Troceado, análisis y guardado de una importación.

use axum::{Json, Router, routing::post};
use serde_json::{Value, json};
use uuid::Uuid;

use super::*;
use crate::{
    external_search::CatalogSettings,
    import_input::execute_request,
    support_tests::{SPEND, database, fake_llm, new_user, serve},
};

fn mal(count: usize) -> String {
    let blocks: String = (0..count)
        .map(|n| format!("<anime><series_title>Serie {n:03}</series_title></anime>\n"))
        .collect();
    format!("<myanimelist><myinfo/>\n{blocks}</myanimelist>")
}

#[test]
fn long_lists_are_split_without_losing_or_reordering_entries() {
    for source in [Source::Mal, Source::Text] {
        let small = mal(30);
        assert_eq!(split_content(source, "uno\ndos\ntres"), ["uno\ndos\ntres"]);
        if source == Source::Mal {
            assert_eq!(split_content(source, &small).len(), 1);
        }
    }
    let chunks = split_content(Source::Mal, &mal(65));
    assert_eq!(chunks.len(), 3);
    for chunk in &chunks {
        assert!(chunk.starts_with("<myanimelist><myinfo/>\n"), "cabecera");
    }
    let titles: Vec<_> = chunks
        .iter()
        .flat_map(|chunk| chunk.split("<series_title>").skip(1))
        .map(|rest| rest.split('<').next().unwrap().to_owned())
        .collect();
    let expected: Vec<_> = (0..65).map(|n| format!("Serie {n:03}")).collect();
    assert_eq!(titles, expected);

    let lines: Vec<_> = (0..65).map(|n| format!("Título {n:03}")).collect();
    let chunks = split_content(Source::Text, &lines.join("\r\n\r\n"));
    assert_eq!(chunks.len(), 3);
    assert_eq!(chunks.join("\n"), lines.join("\n"));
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
    assert_eq!(response.warnings.len(), 1, "{:?}", response.warnings);
    assert!(response.warnings[0].contains("bloque 2 de 3"));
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

    let response = execute(
        &mut db.acquire().await.unwrap(),
        &catalog().await,
        user,
        entries,
    )
    .await;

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

    let response = execute(
        &mut db.acquire().await.unwrap(),
        &catalog().await,
        user,
        entries,
    )
    .await;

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

    let response = execute(
        &mut db.acquire().await.unwrap(),
        &catalog().await,
        user,
        entries,
    )
    .await;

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
