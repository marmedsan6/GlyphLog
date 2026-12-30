//! Series y películas: alta desde el catálogo, temporadas, visionados y duplicados.

use std::{collections::HashMap, sync::Arc};

use super::*;
use crate::{
    auth::JwtVerifier,
    collection::EntryCreate,
    collection_service,
    details_service::{self, CatalogLink},
    entry_repository::EntryType,
    error::ApiError,
    support_tests::{FakeTrakt, new_work_id},
    work::DetailSource,
    works_repository,
};

fn verifier() -> JwtVerifier {
    JwtVerifier::new(KEY, Algorithm::HS256)
}

fn path_of(entry: &Value) -> String {
    format!("/api/v1/entries/{}", entry["id"].as_str().unwrap())
}

/// Alta con el catálogo falso: la ruta HTTP usaría el de verdad.
async fn add(
    api: &Api,
    user: &Session,
    trakt: &FakeTrakt,
    fields: &[(&str, &str)],
) -> Result<Value, ApiError> {
    let fields: HashMap<_, _> = fields
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect();
    collection_service::create_entry(
        &api.db,
        &verifier(),
        &crate::rate_limit::RateLimiter::new("20/minute", "20/minute"),
        &crate::rate_limit::RateLimiter::new("30/minute", "30/minute"),
        &user.token,
        EntryCreate::parse(fields).map(|data| (data, None)),
        Arc::new(trakt.catalog()),
    )
    .await
    .map(|entry| serde_json::to_value(entry).unwrap())
}

fn from_catalog<'a>(
    kind: &'a str,
    title: &'a str,
    status: &'a str,
    id: &'a str,
) -> [(&'a str, &'a str); 5] {
    [
        ("title", title),
        ("type", kind),
        ("status", status),
        ("external_source", "trakt"),
        ("external_id", id),
    ]
}

/// La ficha con el catálogo falso, después de que lo guardado haya caducado.
async fn refreshed(api: &Api, user: &Session, trakt: &FakeTrakt, id: &str, entry: &Value) -> Value {
    sqlx::query("UPDATE works SET fetched_at = now() - interval '2 days' WHERE external_id = $1")
        .bind(id)
        .execute(&api.db)
        .await
        .unwrap();
    let entry = Uuid::parse_str(entry["id"].as_str().unwrap()).unwrap();
    let details = details_service::entry_details(
        &api.db,
        &verifier(),
        &user.token,
        &trakt.catalog(),
        Ok(entry),
    )
    .await
    .unwrap();
    serde_json::to_value(details).unwrap()
}

fn progress(entry: &Value) -> (Option<f64>, Option<f64>) {
    (
        entry["current_progress"].as_f64(),
        entry["progress_total"].as_f64(),
    )
}

async fn events(api: &Api, entry: &Value) -> Vec<(f64, String)> {
    sqlx::query_as(
        "SELECT current_value::float8, unit::text FROM progress_events
         WHERE entry_id = $1::uuid ORDER BY recorded_at",
    )
    .bind(entry["id"].as_str())
    .fetch_all(&api.db)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_series_is_one_entry_that_counts_the_episodes_of_every_season() {
    let api = Api::start().await;
    let (trakt, id, user) = (FakeTrakt::start().await, new_work_id(), api.session().await);
    trakt.show(
        &id,
        "Serie",
        "returning series",
        &[(10, 10), (8, 8), (2, 6)],
    );
    let entry = add(
        &api,
        &user,
        &trakt,
        &from_catalog("series", "Serie", "watching", &id),
    )
    .await
    .unwrap();
    assert_eq!(progress(&entry), (Some(0.0), Some(24.0)));
    assert_eq!(entry["progress_unit"], "episodes");
    assert_eq!(entry["release_status"], "ongoing");
    assert_eq!(
        entry["seasons"],
        json!([
            {"number": 1, "episodes": 10, "aired": 10},
            {"number": 2, "episodes": 8, "aired": 8},
            {"number": 3, "episodes": 6, "aired": 2},
        ])
    );
    let (_, page) = api.get("/api/v1/entries/?type=series", &user.token).await;
    assert_eq!(page["entries"][0]["seasons"], entry["seasons"]);
    assert_eq!(page["entries"][0]["year"], 2010);

    let advance = format!("{}/progress", path_of(&entry));
    let (status, body) = api
        .post(&advance, &user.token, json!({"new_value": 20}))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // El 21 está anunciado: ni desde el progreso ni desde la edición, ni al completar.
    for (path, body, put) in [
        (&advance, json!({"new_value": 21}), false),
        (
            &advance,
            json!({"new_value": 24, "mark_completed": true}),
            false,
        ),
        (&path_of(&entry), json!({"current_progress": 21}), true),
    ] {
        let (status, error) = if put {
            api.put(path, &user.token, body).await
        } else {
            api.post(path, &user.token, body).await
        };
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(error.to_string().contains("De momento van 20"), "{error}");
    }

    // Una temporada más: crece el total sin contar como actividad.
    let before = api.get(&path_of(&entry), &user.token).await.1;
    trakt.show(
        &id,
        "Serie",
        "returning series",
        &[(10, 10), (8, 8), (6, 6), (1, 5)],
    );
    let details = refreshed(&api, &user, &trakt, &id, &entry).await;
    assert_eq!(details["episodes"]["aired"], 25);
    assert_eq!(details["episodes"]["next_number"], 26);
    assert_eq!(details["episodes"]["new_season"], Value::Null);
    let after = api.get(&path_of(&entry), &user.token).await.1;
    assert_eq!(progress(&after), (Some(20.0), Some(29.0)));
    assert_eq!(after["updated_at"], before["updated_at"]);
    // Y si la recortan, baja, pero nunca por debajo de lo visto.
    trakt.show(&id, "Serie", "canceled", &[(10, 10), (8, 8), (3, 3)]);
    refreshed(&api, &user, &trakt, &id, &entry).await;
    let after = api.get(&path_of(&entry), &user.token).await.1;
    assert_eq!(progress(&after), (Some(20.0), Some(21.0)));
    assert_eq!(after["release_status"], "finished");
    // Terminada y con todo visto, se completa sola.
    let (_, done) = api
        .post(&advance, &user.token, json!({"new_value": 21}))
        .await;
    assert_eq!(done["status"], "completed", "{done}");
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_new_season_is_announced_without_reopening_the_series() {
    let api = Api::start().await;
    let (trakt, id, user) = (FakeTrakt::start().await, new_work_id(), api.session().await);
    trakt.show(&id, "Vuelve", "ended", &[(10, 10), (10, 10)]);
    let entry = add(
        &api,
        &user,
        &trakt,
        &from_catalog("series", "Vuelve", "completed", &id),
    )
    .await
    .unwrap();
    assert_eq!(progress(&entry), (Some(20.0), Some(20.0)));
    assert!(
        events(&api, &entry).await.is_empty(),
        "no lo ha visto ahora"
    );
    let details = refreshed(&api, &user, &trakt, &id, &entry).await;
    assert_eq!(details["episodes"]["new_season"], Value::Null);

    trakt.show(
        &id,
        "Vuelve",
        "returning series",
        &[(10, 10), (10, 10), (0, 8)],
    );
    let details = refreshed(&api, &user, &trakt, &id, &entry).await;
    assert_eq!(details["episodes"]["new_season"], 3);
    let after = api.get(&path_of(&entry), &user.token).await.1;
    assert_eq!(after["status"], "completed");
    assert_eq!(progress(&after), (Some(20.0), Some(28.0)));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_movie_is_seen_or_not() {
    let api = Api::start().await;
    let (trakt, id, user) = (FakeTrakt::start().await, new_work_id(), api.session().await);
    trakt.movie(&id, "Arrival", 2016);
    let entry = add(
        &api,
        &user,
        &trakt,
        &from_catalog("movie", "Arrival", "completed", &id),
    )
    .await
    .unwrap();
    assert_eq!(progress(&entry), (Some(1.0), Some(1.0)));
    assert_eq!(entry["progress_unit"], "views");
    assert_eq!(events(&api, &entry).await, [(1.0, "views".to_owned())]);

    let path = path_of(&entry);
    for status in ["watching", "on_hold"] {
        let (code, error) = api.put(&path, &user.token, json!({"status": status})).await;
        assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY, "{error}");
    }
    let wrong = [("title", "Otra"), ("type", "movie"), ("status", "watching")];
    let (code, _) = api.create(&user.token, &wrong).await;
    assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY);

    // Estado y progreso van siempre juntos, venga el cambio por donde venga.
    let (_, entry) = api
        .put(&path, &user.token, json!({"status": "plan_to_watch"}))
        .await;
    assert_eq!(
        (&entry["status"], progress(&entry).0),
        (&json!("plan_to_watch"), Some(0.0))
    );
    let advance = format!("{path}/progress");
    let (_, entry) = api
        .post(&advance, &user.token, json!({"new_value": 1}))
        .await;
    assert_eq!(entry["status"], "completed", "{entry}");
    let (_, entry) = api
        .put(&path, &user.token, json!({"current_progress": 0}))
        .await;
    assert_eq!(entry["status"], "plan_to_watch", "{entry}");
    let (code, _) = api
        .post(&advance, &user.token, json!({"new_value": 2}))
        .await;
    assert_eq!(code, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(events(&api, &entry).await.len(), 4);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn two_movies_can_share_the_title_but_not_the_work() {
    let api = Api::start().await;
    let (trakt, user) = (FakeTrakt::start().await, api.session().await);
    let (old, new) = (new_work_id(), new_work_id());
    trakt.movie(&old, "Dune", 1984);
    trakt.movie(&new, "Dune", 2021);
    let dune = |id| from_catalog("movie", "Dune", "plan_to_watch", id);
    for id in [&old, &new] {
        add(&api, &user, &trakt, &dune(id)).await.unwrap();
    }
    let again = add(&api, &user, &trakt, &dune(&new)).await;
    assert!(matches!(again, Err(ApiError::Conflict(_))), "{again:?}");

    // Escrita a mano: con el año de una de ellas, o sin año, es la misma.
    let by_hand = |year: Option<&'static str>| {
        let fields = [
            ("title", "Dune"),
            ("type", "movie"),
            ("status", "completed"),
        ];
        let fields: Vec<_> = fields
            .into_iter()
            .chain(year.map(|year| ("year", year)))
            .collect();
        let (api, user) = (&api, &user);
        async move { api.create(&user.token, &fields).await.0 }
    };
    assert_eq!(by_hand(Some("1984")).await, StatusCode::CONFLICT);
    assert_eq!(by_hand(None).await, StatusCode::CONFLICT);
    assert_eq!(by_hand(Some("2000")).await, StatusCode::CREATED);
    assert_eq!(by_hand(Some("2000")).await, StatusCode::CONFLICT);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn the_same_number_is_another_work_as_a_series_or_as_a_movie() {
    let api = Api::start().await;
    let (trakt, id, user) = (FakeTrakt::start().await, new_work_id(), api.session().await);
    trakt.show(&id, "Serie", "ended", &[(5, 5)]);
    trakt.movie(&id, "Película", 1999);
    let series = add(
        &api,
        &user,
        &trakt,
        &from_catalog("series", "Serie", "plan_to_watch", &id),
    )
    .await
    .unwrap();
    let movie = add(
        &api,
        &user,
        &trakt,
        &from_catalog("movie", "Película", "plan_to_watch", &id),
    )
    .await
    .unwrap();
    assert_eq!(
        (&series["year"], &movie["year"]),
        (&json!(2010), &json!(1999))
    );
    for (entry, page) in [(&series, "shows"), (&movie, "movies")] {
        let details = refreshed(&api, &user, &trakt, &id, entry).await;
        assert_eq!(
            details["overview"]["attribution"]["source_url"],
            format!("https://trakt.tv/{page}/obra-{id}")
        );
    }

    // Al cambiar de tipo, ese número ya no señala a su obra.
    let (status, changed) = api
        .put(&path_of(&series), &user.token, json!({"type": "movie"}))
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["external_id"], Value::Null);
    assert_eq!(changed["seasons"], Value::Null);
    assert_eq!(
        (progress(&changed), &changed["progress_unit"]),
        ((Some(0.0), Some(1.0)), &json!("views"))
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_outage_does_not_stop_adding_and_a_made_up_work_does() {
    let api = Api::start().await;
    let (trakt, id, user) = (FakeTrakt::start().await, new_work_id(), api.session().await);
    let unknown = add(
        &api,
        &user,
        &trakt,
        &from_catalog("movie", "No existe", "completed", &new_work_id()),
    )
    .await;
    assert!(matches!(unknown, Err(ApiError::Invalid(_))), "{unknown:?}");

    *trakt.down.lock().unwrap() = true;
    let entry = add(
        &api,
        &user,
        &trakt,
        &from_catalog("series", "Luego", "watching", &id),
    )
    .await
    .unwrap();
    assert_eq!(progress(&entry), (Some(0.0), None));

    *trakt.down.lock().unwrap() = false;
    trakt.show(&id, "Luego", "ended", &[(6, 6)]);
    refreshed(&api, &user, &trakt, &id, &entry).await;
    let entry = api.get(&path_of(&entry), &user.token).await.1;
    assert_eq!(progress(&entry), (Some(0.0), Some(6.0)));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn restarting_a_seen_movie_leaves_it_pending() {
    let api = Api::start().await;
    let user = api.session().await;
    let fields = [
        ("title", "Solaris"),
        ("type", "movie"),
        ("status", "completed"),
    ];
    let (_, entry) = api.create(&user.token, &fields).await;
    let reset = format!("{}/progress/reset", path_of(&entry));
    let (status, entry) = api
        .post(
            &reset,
            &user.token,
            json!({"new_type": "movie", "new_unit": "views"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(entry["status"], "plan_to_watch");
    assert_eq!(progress(&entry), (Some(0.0), Some(1.0)));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn adding_the_same_title_twice_at_once_creates_one_entry() {
    let api = Api::start().await;
    let user = api.session().await;
    for round in 0..8 {
        let title = format!("A la vez {round}");
        let plain = [
            ("title", title.as_str()),
            ("type", "movie"),
            ("status", "plan_to_watch"),
        ];
        let dated = [plain[0], plain[1], plain[2], ("year", "2021")];
        // Con año y sin él son claves distintas en el índice.
        let (one, other) = tokio::join!(
            api.create(&user.token, &plain),
            api.create(&user.token, &dated)
        );
        let mut both = [one.0, other.0];
        both.sort();
        assert_eq!(both, [StatusCode::CREATED, StatusCode::CONFLICT], "{title}");
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_work_is_not_repeated_through_a_restart_or_a_padded_id() {
    let api = Api::start().await;
    let (trakt, id, user) = (FakeTrakt::start().await, new_work_id(), api.session().await);
    trakt.movie(&id, "Fargo", 2010);
    trakt.show(&id, "Fargo", "ended", &[(5, 5)]);
    let kind = |kind, id| from_catalog(kind, "Fargo", "plan_to_watch", id);
    add(&api, &user, &trakt, &kind("movie", &id)).await.unwrap();
    let padded = format!("00{id}");
    let again = add(&api, &user, &trakt, &kind("movie", &padded)).await;
    assert!(matches!(again, Err(ApiError::Conflict(_))), "{again:?}");

    let series = add(&api, &user, &trakt, &kind("series", &id))
        .await
        .unwrap();
    let reset = format!("{}/progress/reset", path_of(&series));
    let (status, body) = api
        .post(&reset, &user.token, json!({"new_type": "movie"}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let series = api.get(&path_of(&series), &user.token).await.1;
    assert_eq!(
        (&series["type"], &series["external_id"]),
        (&json!("series"), &json!(id))
    );
    assert!(events(&api, &series).await.is_empty());
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn the_catalog_sets_the_total_of_a_linked_series() {
    let api = Api::start().await;
    let (trakt, id, user) = (FakeTrakt::start().await, new_work_id(), api.session().await);
    trakt.show(&id, "A mano", "ended", &[(12, 12), (12, 12)]);
    let fields = [
        ("title", "A mano"),
        ("type", "series"),
        ("status", "watching"),
        ("progress_total", "10"),
    ];
    let (_, entry) = api.create(&user.token, &fields).await;
    let link = CatalogLink::parse(json!({"external_id": id}));
    let entry_id = Uuid::parse_str(entry["id"].as_str().unwrap()).unwrap();
    let linked = details_service::link(
        &api.db,
        &verifier(),
        &user.token,
        &trakt.catalog(),
        link.map(|link| (entry_id, link)),
    )
    .await
    .unwrap();
    let linked = serde_json::to_value(linked).unwrap();
    assert_eq!(progress(&linked), (Some(0.0), Some(24.0)));

    let put = async |body| api.put(&path_of(&entry), &user.token, body).await;
    let (status, body) = put(json!({"progress_total": 10})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    let (status, body) = put(json!({"progress_total": 24, "notes": "igual"})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let reset = format!("{}/progress/reset", path_of(&entry));
    let (_, body) = api
        .post(&reset, &user.token, json!({"new_progress_total": 10}))
        .await;
    assert_eq!(progress(&body), (Some(0.0), Some(24.0)));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_late_or_broken_answer_does_not_undo_what_the_catalog_already_said() {
    let api = Api::start().await;
    let (trakt, id, user) = (FakeTrakt::start().await, new_work_id(), api.session().await);
    trakt.show(&id, "Serie", "returning series", &[(24, 24)]);
    let fields = from_catalog("series", "Serie", "watching", &id);
    let entry = add(&api, &user, &trakt, &fields).await.unwrap();
    let stored = async || {
        works_repository::find(&api.db, DetailSource::Trakt, EntryType::Series, &id)
            .await
            .unwrap()
            .unwrap()
    };
    let old = stored().await;
    trakt.show(&id, "Serie", "returning series", &[(24, 25)]);
    refreshed(&api, &user, &trakt, &id, &entry).await;
    // La consulta que empezó antes termina después.
    let saved = works_repository::save(
        &api.db,
        DetailSource::Trakt,
        EntryType::Series,
        &id,
        &old.work,
        old.fetched_at,
    )
    .await
    .unwrap();
    assert!(!saved);
    assert_eq!(stored().await.work.total, Some(25));

    trakt.set(&format!("/shows/{id}/seasons"), json!({"error": "x"}));
    refreshed(&api, &user, &trakt, &id, &entry).await;
    let entry = api.get(&path_of(&entry), &user.token).await.1;
    assert_eq!(progress(&entry), (Some(0.0), Some(25.0)));
    assert_eq!(
        entry["seasons"],
        json!([{"number": 1, "episodes": 25, "aired": 24}])
    );
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_unseen_movie_can_be_dropped_without_inventing_a_viewing() {
    let api = Api::start().await;
    let user = api.session().await;
    let fields = [
        ("title", "Stalker"),
        ("type", "movie"),
        ("status", "plan_to_watch"),
    ];
    let (_, entry) = api.create(&user.token, &fields).await;
    let (status, body) = api
        .post(
            &format!("{}/progress", path_of(&entry)),
            &user.token,
            json!({"new_value": 0, "status": "dropped"}),
        )
        .await;
    assert_eq!(
        (status, &body["status"]),
        (StatusCode::OK, &json!("dropped"))
    );
    assert!(events(&api, &entry).await.is_empty());
}
