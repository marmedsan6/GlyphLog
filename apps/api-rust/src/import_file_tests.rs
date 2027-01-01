//! Exportaciones de MyAnimeList, Kitsu y AniList con la forma de las reales.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{Json, Router, http::StatusCode, routing::post};
use serde_json::{Value, json};

use super::*;
use crate::{external_search::CatalogSettings, support_tests::serve};

fn file(content: &str) -> ListFile {
    read(content).unwrap().expect("es una exportación conocida")
}

fn refused(content: &str) -> String {
    match read(content) {
        Err(ApiError::Invalid(message)) => message,
        other => panic!("{other:?}"),
    }
}

/// AniList falso: conoce las obras pares y contesta `answers` veces antes de pedir una pausa.
async fn catalog(answers: usize) -> (ExternalSearchService, Arc<Mutex<Vec<Value>>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let app = Router::new().route(
        "/",
        post(move |Json(body): Json<Value>| {
            let seen = seen.clone();
            async move {
                let mut seen = seen.lock().unwrap();
                seen.push(body["variables"].clone());
                if seen.len() > answers {
                    return (
                        StatusCode::TOO_MANY_REQUESTS,
                        [("retry-after", "60")],
                        Json(json!({})),
                    );
                }
                let media: Vec<_> = body["variables"]["ids"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(Value::as_i64)
                    .filter(|id| id % 2 == 0)
                    .map(|id| {
                        json!({"id": id, "idMal": id, "title": {"romaji": format!("Obra {id}")},
                               "seasonYear": 2020, "startDate": {"year": 2010},
                               "episodes": 12, "chapters": 90})
                    })
                    .collect();
                let page = json!({"data": {"Page": {"media": media}}});
                (StatusCode::OK, [("retry-after", "0")], Json(page))
            }
        }),
    );
    let catalog = ExternalSearchService::new(CatalogSettings {
        anilist_url: serve(app).await,
        ..CatalogSettings::default()
    });
    (catalog, asked)
}

fn soon() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

fn summary(entry: &ParsedEntry) -> (&str, &str, Option<i32>, Option<&str>, Option<&str>) {
    (
        &entry.title,
        entry.status.as_str(),
        entry.rating,
        entry.current_progress.as_deref(),
        entry.progress_total.as_deref(),
    )
}

#[test]
fn a_myanimelist_export_keeps_chapters_apart_from_volumes() {
    let file = file(
        "\u{feff}<?xml version=\"1.0\"?><myanimelist><myinfo><user_name>x</user_name></myinfo>
        <anime>
            <series_animedb_id>1535</series_animedb_id>
            <series_title><![CDATA[Death & Note]]></series_title>
            <series_episodes>37</series_episodes>
            <my_watched_episodes>12</my_watched_episodes>
            <my_score>9</my_score><my_status>On-Hold</my_status>
            <my_comments><![CDATA[ con mi hermana ]]></my_comments>
        </anime>
        <manga>
            <manga_mangadb_id>2</manga_mangadb_id>
            <manga_title>Tom &amp; Jerry</manga_title>
            <manga_volumes>10</manga_volumes><manga_chapters>0</manga_chapters>
            <my_read_volumes>5</my_read_volumes><my_read_chapters>0</my_read_chapters>
            <my_score>0</my_score><my_status>Plan to Read</my_status><my_comments></my_comments>
        </manga>
        <anime><series_title>Sin estado</series_title></anime></myanimelist>",
    );
    assert_eq!(file.ids, Ids::MyAnimeList);
    assert_eq!(
        file.rows,
        [
            Row {
                id: Some(1535),
                title: Some("Death & Note".into()),
                kind: EntryType::Anime,
                status: EntryStatus::OnHold,
                rating: Some(9),
                progress: 12,
                total: Some(37),
                notes: Some("con mi hermana".into()),
            },
            Row {
                id: Some(2),
                title: Some("Tom & Jerry".into()),
                kind: EntryType::Manga,
                status: EntryStatus::PlanToWatch,
                rating: None,
                progress: 0,
                total: None,
                notes: None,
            },
        ]
    );
    assert_eq!(
        file.warnings,
        ["Obras del fichero que no se han podido leer: 1."]
    );
}

#[test]
fn a_cut_or_broken_file_is_reported_and_other_text_is_left_to_the_model() {
    let cut = file(
        "<myanimelist><anime><series_title>Entera</series_title><my_status>2</my_status></anime>
         <anime><series_title>A med",
    );
    assert_eq!(cut.rows.len(), 1);
    assert!(cut.warnings[0].contains("cortado"));

    let broken = r#"{"lists":[{"series_id":1,"series_type":0,"status":0},{"series_id"#;
    assert!(refused(broken).contains("dañado"));
    let many =
        "<anime><series_title>A</series_title><my_status>1</my_status></anime>".repeat(5_001);
    assert!(refused(&format!("<myanimelist>{many}</myanimelist>")).contains("5001 obras"));

    for other in [
        "Death Note - 9/10",
        r#"{"lists":[{"title":"Akira"}]}"#,
        "<table></table>",
    ] {
        assert!(read(other).unwrap().is_none(), "{other}");
    }
}

#[test]
fn anilist_codes_and_score_scales_are_translated() {
    let export = |score_type: u8, scores: &[Value]| {
        let rows: Vec<_> = scores
            .iter()
            .zip((0..6).cycle())
            .map(|(score, status)| {
                json!({"series_id": 1, "series_type": status % 2, "status": status,
                       "score": score, "progress": 3, "notes": null, "custom_lists": "[]"})
            })
            .collect();
        file(&json!({"user": {"score_type": score_type, "email": "x"}, "lists": rows}).to_string())
    };
    let ratings = |file: ListFile| file.rows.iter().map(|row| row.rating).collect::<Vec<_>>();

    let all = export(
        3,
        &[
            json!(85),
            json!(0),
            json!("100"),
            json!(3),
            json!(null),
            json!(54),
        ],
    );
    let statuses: Vec<_> = all.rows.iter().map(|row| row.status.as_str()).collect();
    assert_eq!(
        statuses,
        [
            "watching",
            "plan_to_watch",
            "completed",
            "dropped",
            "on_hold",
            "watching"
        ]
    );
    assert_eq!(all.rows[1].kind, EntryType::Manga);
    // Con una nota por encima de 10, la escala es de 0 a 100 aunque la persona vea estrellas.
    assert_eq!(
        ratings(all),
        [Some(9), None, Some(10), Some(1), None, Some(5)]
    );
    assert_eq!(
        ratings(export(2, &[json!(7), json!(10)])),
        [Some(7), Some(10)]
    );
    assert_eq!(
        ratings(export(3, &[json!(4), json!(5)])),
        [Some(8), Some(10)]
    );
    assert_eq!(
        ratings(export(4, &[json!(2), json!(3)])),
        [Some(7), Some(10)]
    );

    let unknown = file(r#"{"lists":[{"series_id":1,"series_type":7,"status":0}]}"#);
    assert_eq!((unknown.rows.len(), unknown.warnings.len()), (0, 1));
}

#[tokio::test]
async fn works_without_a_title_take_it_from_anilist() {
    let (catalog, asked) = catalog(9).await;
    let rows: Vec<_> = [(2, 0, 2, 0), (4, 1, 0, 5), (3, 0, 0, 1)]
        .map(|(id, kind, status, progress)| {
            json!({"series_id": id, "series_type": kind, "status": status, "progress": progress})
        })
        .into();
    let file = file(&json!({"lists": rows}).to_string());

    let (entries, warnings) = file.resolve(&catalog, soon()).await;

    assert_eq!(
        entries.iter().map(summary).collect::<Vec<_>>(),
        [
            // Acabada sin apuntar los episodios: los tiene todos.
            ("Obra 2", "completed", None, Some("12"), Some("12")),
            ("Obra 4", "watching", None, Some("5"), Some("90")),
        ]
    );
    assert_eq!((entries[0].year, entries[1].year), (Some(2020), Some(2010)));
    assert_eq!(
        warnings,
        ["Obras del fichero que ya no están en AniList: 1."]
    );
    assert_eq!(
        *asked.lock().unwrap(),
        [
            json!({"ids": [2, 3], "type": "ANIME"}),
            json!({"ids": [4], "type": "MANGA"})
        ]
    );
}

#[tokio::test]
async fn what_anilist_does_not_answer_waits_for_another_try_even_with_a_title() {
    let (catalog, asked) = catalog(1).await;
    let blocks: String = (1..=120)
        .map(|n| {
            // Los impares no están en AniList.
            let id = if n == 1 { 1 } else { n * 2 };
            format!(
                "<anime><series_animedb_id>{id}</series_animedb_id>
                 <series_title>Propio {n}</series_title><my_status>Watching</my_status></anime>"
            )
        })
        .collect();
    let content = format!("<myanimelist>{blocks}</myanimelist>");

    let (entries, warnings) = file(&content).resolve(&catalog, soon()).await;

    assert_eq!(entries.len(), 50, "las de la primera página");
    assert_eq!(entries[0].title, "Propio 1", "AniList no la tiene");
    assert_eq!(entries[0].anilist_id, None);
    assert_eq!(entries[1].title, "Obra 4");
    assert_eq!(entries[1].anilist_id.as_deref(), Some("4"));
    assert!(warnings[0].contains("faltan 70 obras"), "{warnings:?}");
    assert_eq!(
        asked.lock().unwrap().len(),
        2,
        "no se insiste tras el límite"
    );

    // Al subirla otra vez, lo que ya contestó AniList no se vuelve a pedir.
    let (entries, _) = file(&content).resolve(&catalog, soon()).await;
    assert_eq!(entries.len(), 50);
    assert_eq!(asked.lock().unwrap().len(), 2);
}

#[test]
fn a_hostile_file_is_read_in_one_pass_and_its_numbers_are_bounded() {
    // Con una búsqueda del cierre por cada apertura, esto tardaba minutos.
    let hostile = "<anime><manga></manga>".repeat(130_000);
    let started = Instant::now();
    let rows = file(&format!("<myanimelist>{hostile}</myanimelist>")).rows;
    assert!(rows.is_empty());
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );

    let row = &file(
        "<myanimelist><anime><series_animedb_id>2147483648</series_animedb_id>
         <series_title>A\0B</series_title><series_episodes>4294967295</series_episodes>
         <my_status>1</my_status><my_comments>\0</my_comments></anime></myanimelist>",
    )
    .rows[0];
    assert_eq!((row.id, row.total), (None, None));
    assert_eq!((row.title.as_deref(), &row.notes), (Some("AB"), &None));
}

#[tokio::test]
async fn an_empty_export_says_so() {
    let (catalog, _) = catalog(1).await;
    let file = file("<myanimelist><myinfo/></myanimelist>");
    let (entries, warnings) = file.resolve(&catalog, soon()).await;
    assert!(entries.is_empty());
    assert_eq!(warnings, ["El fichero no trae ninguna obra."]);
    // Vacía también es una exportación: no se manda al modelo.
    assert!(
        read(r#"{"user":{"score_type":2},"lists":[]}"#)
            .unwrap()
            .is_some()
    );
}
