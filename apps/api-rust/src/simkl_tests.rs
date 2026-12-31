use super::*;
use crate::support_tests::{FakeTrakt, database, new_user, new_work_id, serve};
use axum::{Json, Router, body::Bytes, extract::State, http::Uri};
use std::sync::Mutex;

#[derive(Default)]
struct Fake {
    calls: Vec<(String, Value)>,
    challenge: String,
    activities: Value,
    items: Value,
    shows: Value,
    movies: Value,
    ratings: Value,
    reject: Option<&'static str>,
    failure: Option<StatusCode>,
    read_only: bool,
    not_found: Value,
}
type Shared = Arc<Mutex<Fake>>;

async fn handle(State(fake): State<Shared>, uri: Uri, body: Bytes) -> (StatusCode, Json<Value>) {
    let mut f = fake.lock().unwrap();
    let path = uri.path();
    if path == "/oauth2/token" {
        let form: HashMap<String, String> = serde_urlencoded::from_bytes(&body).unwrap();
        assert_eq!(form["client_id"], "test");
        if let Some(verifier) = form.get("code_verifier") {
            assert_eq!(
                URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)),
                f.challenge
            );
        }
        f.calls.push((form["grant_type"].clone(), Value::Null));
        if let Some(code) = f.reject {
            return (StatusCode::BAD_REQUEST, Json(json!({"error":code})));
        }
        let scope = if f.read_only {
            "media:read"
        } else {
            "media:read media:write"
        };
        return (
            StatusCode::OK,
            Json(
                json!({"scope":scope,"access_token":format!("fake-access-{}",f.calls.len()),"refresh_token":"fake-refresh","expires_in":604800}),
            ),
        );
    }
    if path == "/oauth2/revoke" {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({})));
    }
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    f.calls.push((uri.to_string(), body.clone()));
    if let Some(code) = f.failure.take() {
        return (code, Json(json!({"error":"insufficient_scope"})));
    }
    let value = match path {
        "/sync/activities" => f.activities.clone(),
        "/sync/all-items/anime" => f.items.clone(),
        "/sync/all-items/shows" => f.shows.clone(),
        "/sync/all-items/movies" => f.movies.clone(),
        "/sync/ratings/anime" => f.ratings.clone(),
        "/anilist" => {
            json!({"data":{"Page":{"media":[{"id":4,"idMal":44,"title":{"english":"Cuatro"},"episodes":12,"season":"FALL","seasonYear":2020,"genres":["Drama"],"status":"FINISHED","coverImage":{"large":"https://example.invalid/a"}}]}}})
        }
        _ => json!({"not_found":{"shows":f.not_found,"movies":f.not_found}}),
    };
    (StatusCode::OK, Json(value))
}
async fn fixture() -> (Simkl, PgPool, Uuid, Shared) {
    fixture_with(ExternalSearchService::new(Default::default())).await
}
async fn fixture_with(catalog: ExternalSearchService) -> (Simkl, PgPool, Uuid, Shared) {
    let fake = Shared::default();
    let base = serve(Router::new().fallback(handle).with_state(fake.clone())).await;
    let service = Simkl {
        anilist: AniListClient {
            url: format!("{base}/anilist"),
            limited_until: Default::default(),
        },
        catalog: Arc::new(catalog),
        lookups: Lookups::default(),
        authorize: Url::parse(&format!("{base}/authorize")).unwrap(),
        base,
        http: Client::new(),
        client: "test".into(),
        secret: String::new(),
        redirect: "http://localhost/cb".into(),
        key: LessSafeKey::new(UnboundKey::new(&aead::AES_256_GCM, &[7; 32]).unwrap()),
    };
    let pool = database().await;
    let user = new_user(&pool).await;
    (service, pool, user, fake)
}
fn callback(state: &str) -> SimklCallback {
    SimklCallback {
        code: "test".into(),
        state: state.into(),
        iss: "https://simkl.com".into(),
    }
}
async fn start(s: &Simkl, p: &PgPool, u: Uuid, f: &Shared) -> String {
    let url = Url::parse(&s.authorize(p, u).await.unwrap().authorize_url).unwrap();
    let q: HashMap<_, _> = url.query_pairs().collect();
    assert_eq!(q["scope"], "media:read media:write");
    assert_eq!(q["code_challenge_method"], "S256");
    f.lock().unwrap().challenge = q["code_challenge"].to_string();
    q["state"].to_string()
}
async fn connect(s: &Simkl, p: &PgPool, u: Uuid, f: &Shared) -> Uuid {
    let state = start(s, p, u, f).await;
    assert!(s.callback(p, u, callback(&state)).await.unwrap().connected);
    db::snapshot(p, u).await.unwrap().unwrap().0
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn oauth_is_single_use_bound_and_refresh_is_serialized() {
    let (s, p, u, f) = fixture().await;
    let other = new_user(&p).await;
    let state = start(&s, &p, u, &f).await;
    assert!(s.callback(&p, other, callback(&state)).await.is_err());
    let mut wrong = callback(&state);
    wrong.iss.push('/');
    assert!(s.callback(&p, u, wrong).await.is_err());
    sqlx::query("UPDATE simkl_authorizations SET expires_at=now() WHERE user_id=$1")
        .bind(u)
        .execute(&p)
        .await
        .unwrap();
    assert!(s.callback(&p, u, callback(&state)).await.is_err());
    let state = start(&s, &p, u, &f).await;
    assert!(s.callback(&p, u, callback(&state)).await.unwrap().can_write);
    assert!(s.callback(&p, u, callback(&state)).await.is_err());
    let (data, grant): (Vec<u8>, Uuid) = sqlx::query_as(
        "UPDATE simkl_connections SET expires_at=now() WHERE user_id=$1 RETURNING tokens,grant_id",
    )
    .bind(u)
    .fetch_one(&p)
    .await
    .unwrap();
    assert!(!String::from_utf8_lossy(&data).contains("fake-"));
    assert!(s.open(other, data).is_err());
    let (a, b) = tokio::join!(
        s.access(&p, u, grant, None, false),
        s.access(&p, u, grant, None, false)
    );
    assert!(a.unwrap() == b.unwrap());
    assert_eq!(f.lock().unwrap().calls.len(), 2);
    f.lock().unwrap().reject = Some("invalid_client");
    sqlx::query("UPDATE simkl_connections SET expires_at=now() WHERE user_id=$1")
        .bind(u)
        .execute(&p)
        .await
        .unwrap();
    assert!(s.access(&p, u, grant, None, false).await.is_err());
    assert!(!status(&p, u, true).await.unwrap().needs_reconnect);
    f.lock().unwrap().reject = Some("invalid_grant");
    assert!(s.access(&p, u, grant, None, false).await.is_err());
    assert!(status(&p, u, true).await.unwrap().needs_reconnect);
    s.disconnect(&p, u).await.unwrap();
    s.disconnect(&p, u).await.unwrap();
    assert!(!status(&p, u, true).await.unwrap().connected);
}
async fn entry(p: &PgPool, u: Uuid, id: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO entries(id,user_id,title,type,status,progress_unit,current_progress,progress_total,rating,external_source,external_id) VALUES(gen_random_uuid(),$1,$2,'anime','watching','episodes',2,12,8,'anilist',$2) RETURNING id").bind(u).bind(id).fetch_one(p).await.unwrap()
}
fn item(id: i32, n: i32) -> Value {
    json!({"show":{"ids":{"anilist":id},"title":id.to_string()},"status":"watching","watched_episodes_count":n,"total_episodes_count":12})
}
fn import_input() -> SimklImport {
    serde_json::from_value(json!({"use_simkl":["1","5"]})).unwrap()
}
#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn import_uses_reviewed_data_and_advances_delta_only_on_apply() {
    let (s, p, u, f) = fixture().await;
    let grant = connect(&s, &p, u, &f).await;
    for id in ["1", "2", "3"] {
        entry(&p, u, id).await;
    }
    let other = new_user(&p).await;
    entry(&p, other, "1").await;
    s.configure(&p, u, SimklSettings { send_changes: true })
        .await
        .unwrap();
    {
        let mut fake = f.lock().unwrap();
        fake.activities = json!({"all":"2026-01-02T03:04:05Z","anime":{"watching":"a"}});
        fake.items = json!({"anime":[item(1,6),item(2,7),item(3,2),item(5,9),{"show":{"title":"cuatro","ids":{"mal":44}},"status":"hold","watched_episodes_count":20},{"show":{"title":"Desconocido"},"status":"watching"}]});
    }
    let view = serde_json::to_value(s.preview(&p, u).await.unwrap()).unwrap();
    assert_eq!(view["created"].as_array().unwrap().len(), 2);
    assert_eq!(view["conflicts"].as_array().unwrap().len(), 2);
    assert_eq!(view["unchanged"], 1);
    assert_eq!(view["skipped"].as_array().unwrap().len(), 1);
    assert!(db::snapshot(&p, u).await.unwrap().unwrap().1.is_none());
    assert!(s.import(&p, other, import_input()).await.is_err());
    entry(&p, u, "5").await;
    let count = f.lock().unwrap().calls.len();
    let result = s.import(&p, u, import_input()).await.unwrap();
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        json!({"created":1,"updated":1,"kept":2})
    );
    assert!(s.import(&p, u, import_input()).await.is_err());
    let values:Vec<(String,i32,Option<i32>)>=sqlx::query_as("SELECT title,current_progress::int,rating::int FROM entries WHERE user_id=$1 ORDER BY external_id").bind(u).fetch_all(&p).await.unwrap();
    assert_eq!(values[0], ("1".into(), 6, Some(8)));
    assert_eq!(values[1].1, 2);
    assert_eq!(values[3], ("Cuatro".into(), 12, None));
    assert_eq!(
        db::entries(&mut p.acquire().await.unwrap(), other, false)
            .await
            .unwrap()[0]
            .state
            .progress,
        Some(2)
    );
    s.send_user(&p, u, grant).await.unwrap();
    s.preview(&p, u).await.unwrap();
    assert_eq!(f.lock().unwrap().calls.len(), count + 1);
    {
        let mut fake = f.lock().unwrap();
        fake.activities = json!({"all":"later","anime":{"rated_at":"later"}});
        fake.items = json!({});
        fake.ratings = json!({"anime":[item(2,3)]});
    }
    s.preview(&p, u).await.unwrap();
    let calls = &f.lock().unwrap().calls;
    for (url, _) in &calls[calls.len() - 2..] {
        assert!(url.contains("date_from=2026-01-02T03%3A04%3A05Z"));
    }
}
async fn edit(p: &PgPool, id: Uuid, status: EntryStatus, progress: i32, rating: Option<i32>) {
    sqlx::query("UPDATE entries SET status=$2,current_progress=$3::int,rating=$4::int,updated_at=now()-interval '15 seconds' WHERE id=$1").bind(id).bind(status).bind(progress).bind(rating).execute(p).await.unwrap();
}
#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn sends_differences_in_order_and_retries_transient_errors() {
    use EntryStatus::*;
    let (s, p, u, f) = fixture().await;
    let grant = connect(&s, &p, u, &f).await;
    let id = entry(&p, u, "9").await;
    edit(&p, id, Watching, 2, Some(8)).await;
    s.configure(&p, u, SimklSettings { send_changes: true })
        .await
        .unwrap();
    f.lock().unwrap().calls.clear();
    s.send_user(&p, u, grant).await.unwrap();
    assert!(f.lock().unwrap().calls.is_empty());
    edit(&p, id, Watching, 4, Some(9)).await;
    f.lock().unwrap().failure = Some(StatusCode::TOO_MANY_REQUESTS);
    assert!(s.send_user(&p, u, grant).await.is_err());
    s.send_user(&p, u, grant).await.unwrap();
    for (status, n, rating) in [
        (Watching, 2, Some(9)),
        (OnHold, 2, Some(9)),
        (OnHold, 2, Some(6)),
        (OnHold, 2, None),
        (Completed, 12, None),
        (Watching, 1, None),
        (Watching, 3, None),
        (Watching, 0, None),
    ] {
        edit(&p, id, status, n, rating).await;
        s.send_user(&p, u, grant).await.unwrap();
    }
    {
        let fake = f.lock().unwrap();
        let paths: Vec<_> = fake
            .calls
            .iter()
            .map(|(url, _)| url.split('?').next().unwrap())
            .collect();
        assert_eq!(
            paths,
            [
                "/sync/history",
                "/sync/history",
                "/sync/history/remove",
                "/sync/add-to-list",
                "/sync/ratings",
                "/sync/ratings/remove",
                "/sync/history",
                // Ni volver a verla ni reiniciarla borran lo ya visto en Simkl.
                "/sync/add-to-list",
                "/sync/history"
            ]
        );
        assert!(fake.calls[1].0.contains("skip_auto_watching=yes"));
        assert_eq!(fake.calls[1].1["shows"][0]["rating"], 9);
        assert_eq!(
            fake.calls[2].1["shows"][0]["episodes"],
            json!([{"number":3},{"number":4}])
        );
    }
    edit(&p, id, Dropped, 0, None).await;
    f.lock().unwrap().failure = Some(StatusCode::FORBIDDEN);
    assert!(s.send_user(&p, u, grant).await.is_err());
    let state = status(&p, u, true).await.unwrap();
    assert!(!state.can_write && !state.send_changes);
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn read_only_reconnect_refresh_after_401_and_expired_preview() {
    let (s, p, u, f) = fixture().await;
    f.lock().unwrap().read_only = true;
    connect(&s, &p, u, &f).await;
    assert!(!status(&p, u, true).await.unwrap().can_write);
    assert!(matches!(
        s.configure(&p, u, SimklSettings { send_changes: true })
            .await,
        Err(ApiError::Conflict(_))
    ));
    f.lock().unwrap().read_only = false;
    connect(&s, &p, u, &f).await;
    {
        let mut fake = f.lock().unwrap();
        fake.calls.clear();
        fake.failure = Some(StatusCode::UNAUTHORIZED);
        fake.activities = json!({"all":"now"});
        fake.items = json!({});
    }
    s.preview(&p, u).await.unwrap();
    {
        let fake = f.lock().unwrap();
        assert_eq!(fake.calls.len(), 4);
        assert_eq!(fake.calls[1].0, "refresh_token");
        assert!(!fake.calls[3].0.contains("date_from"));
    }
    sqlx::query(
        "UPDATE simkl_connections SET preview_at=now()-interval '61 minutes' WHERE user_id=$1",
    )
    .bind(u)
    .execute(&p)
    .await
    .unwrap();
    assert!(matches!(
        s.import(&p, u, import_input()).await,
        Err(ApiError::Conflict(_))
    ));
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn new_entries_are_batched_and_a_bad_item_does_not_block_the_rest() {
    let (s, p, u, f) = fixture().await;
    let grant = connect(&s, &p, u, &f).await;
    s.configure(&p, u, SimklSettings { send_changes: true })
        .await
        .unwrap();
    for external in ["10", "11"] {
        let id = entry(&p, u, external).await;
        edit(&p, id, EntryStatus::Watching, 3, Some(7)).await;
    }
    f.lock().unwrap().failure = Some(StatusCode::UNPROCESSABLE_ENTITY);
    let mut lock = p.begin().await.unwrap();
    assert!(db::claim(&mut lock, u).await.unwrap());
    s.send_user(&p, u, grant).await.unwrap();
    assert_eq!(f.lock().unwrap().calls.len(), 1);
    lock.commit().await.unwrap();
    s.send_user(&p, u, grant).await.unwrap();
    assert!(db::pending(&p, u).await.unwrap().is_empty());
    let fake = f.lock().unwrap();
    assert_eq!(fake.calls.len(), 4);
    assert_eq!(fake.calls[1].1["shows"].as_array().unwrap().len(), 2);
    assert_eq!(
        fake.calls[2].1["shows"][0]["episodes"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn repeated_titles_and_airing_totals_do_not_break_the_import() {
    let (s, p, u, f) = fixture().await;
    connect(&s, &p, u, &f).await;
    // Mismo nombre, otra obra: la importación los distingue por el año.
    let known = entry(&p, u, "90").await;
    sqlx::query("UPDATE entries SET title='Repetido' WHERE id=$1")
        .bind(known)
        .execute(&p)
        .await
        .unwrap();
    let repeated = |id: i32, year: Option<i32>| json!({"show":{"ids":{"anilist":id},"title":"Repetido","year":year},"status":"watching","watched_episodes_count":3,"total_episodes_count":3});
    {
        let mut fake = f.lock().unwrap();
        fake.activities = json!({"all":"a","anime":{"all":"a"}});
        fake.items = json!({"anime":[repeated(91, Some(2020)), repeated(92, None)]});
    }
    let view = serde_json::to_value(s.preview(&p, u).await.unwrap()).unwrap();
    assert_eq!(view["created"][0]["title"], "Repetido (2020)");
    assert_eq!(view["skipped"].as_array().unwrap().len(), 1);
    // Alguien añade esa obra entre la vista previa y la confirmación.
    entry(&p, u, "91").await;
    let result = s.import(&p, u, import_input()).await.unwrap();
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        json!({"created":0,"updated":0,"kept":1})
    );

    {
        let mut fake = f.lock().unwrap();
        fake.activities = json!({"all":"b","anime":{"all":"b"}});
        fake.items = json!({"anime":[item(94, 3)]});
    }
    s.preview(&p, u).await.unwrap();
    s.import(&p, u, import_input()).await.unwrap();
    let total: Option<i32> =
        sqlx::query_scalar("SELECT progress_total::int FROM entries WHERE external_id='94'")
            .fetch_one(&p)
            .await
            .unwrap();
    assert_eq!(total, None);

    {
        let mut fake = f.lock().unwrap();
        fake.activities = json!({"all":"c","anime":{"all":"c"}});
        fake.items = json!({"anime":[item(95, 3)]});
    }
    s.preview(&p, u).await.unwrap();
    // La misma, pero escrita a mano: sin vínculo no choca en el índice de obras.
    let by_hand = entry(&p, u, "95").await;
    sqlx::query("UPDATE entries SET external_source=NULL, external_id=NULL WHERE id=$1")
        .bind(by_hand)
        .execute(&p)
        .await
        .unwrap();
    let result = s.import(&p, u, import_input()).await.unwrap();
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        json!({"created":0,"updated":0,"kept":1})
    );
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn a_preview_without_news_is_already_applied() {
    let (s, p, u, f) = fixture().await;
    connect(&s, &p, u, &f).await;
    entry(&p, u, "1").await;
    {
        let mut fake = f.lock().unwrap();
        fake.activities = json!({"all":"a","anime":{"all":"a"}});
        fake.items = json!({"anime":[item(1, 2)]});
    }
    s.preview(&p, u).await.unwrap();
    assert!(status(&p, u, true).await.unwrap().last_import_at.is_some());
    f.lock().unwrap().calls.clear();
    s.preview(&p, u).await.unwrap();
    assert_eq!(f.lock().unwrap().calls.len(), 1);
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn what_simkl_does_not_know_is_counted_and_never_repeated() {
    let (s, p, u, f) = fixture().await;
    let grant = connect(&s, &p, u, &f).await;
    let id = entry(&p, u, "7").await;
    edit(&p, id, EntryStatus::Completed, 12, None).await;
    s.configure(&p, u, SimklSettings { send_changes: true })
        .await
        .unwrap();
    f.lock().unwrap().calls.clear();

    // Reiniciar sin cambiar de estado no envía nada y tampoco queda pendiente.
    edit(&p, id, EntryStatus::Completed, 0, None).await;
    s.send_user(&p, u, grant).await.unwrap();
    assert!(f.lock().unwrap().calls.is_empty());
    assert!(db::pending(&p, u).await.unwrap().is_empty());

    f.lock().unwrap().not_found = json!([{"ids":{"anilist":7},"to":"hold"}]);
    edit(&p, id, EntryStatus::OnHold, 0, None).await;
    s.send_user(&p, u, grant).await.unwrap();
    s.send_user(&p, u, grant).await.unwrap();
    assert_eq!(f.lock().unwrap().calls.len(), 1);
    assert_eq!(status(&p, u, true).await.unwrap().unsent, 1);

    // Un fallo de la ruta no es culpa del anime: se reintenta y el aviso desaparece al llegar.
    f.lock().unwrap().not_found = json!([]);
    f.lock().unwrap().failure = Some(StatusCode::NOT_FOUND);
    edit(&p, id, EntryStatus::Dropped, 0, None).await;
    assert!(s.send_user(&p, u, grant).await.is_err());
    assert_eq!(db::pending(&p, u).await.unwrap().len(), 1);
    s.send_user(&p, u, grant).await.unwrap();
    assert_eq!(status(&p, u, true).await.unwrap().unsent, 0);
}

/// Obra que Trakt encuentra por su id de IMDb, que aquí es «tt» y el mismo número.
fn on_trakt(trakt: &FakeTrakt, movie: bool, id: &str, title: &str, year: i32) {
    let name = if movie { "movie" } else { "show" };
    let mut item = FakeTrakt::item(id, title, year, if movie { "released" } else { "ended" });
    item["ids"]["imdb"] = json!(format!("tt{id}"));
    trakt.set(
        &format!("/search/imdb/tt{id}"),
        json!([{"type": name, name: item}]),
    );
    trakt.set(&format!("/{name}s/{id}"), item);
}
fn screen_row(id: &str, title: &str, year: i32, status: &str, seen: i32, total: i32) -> Value {
    let name = if total == 0 { "movie" } else { "show" };
    json!({name: {"ids": {"imdb": format!("tt{id}")}, "title": title, "year": year},
        "status": status, "watched_episodes_count": seen, "total_episodes_count": total})
}
async fn screen_entry(
    p: &PgPool,
    u: Uuid,
    kind: EntryType,
    title: &str,
    year: Option<i32>,
    id: Option<&str>,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO entries(id,user_id,title,type,status,progress_unit,current_progress,year,
            external_source,external_id)
        VALUES(gen_random_uuid(),$1,$2,$3,'plan_to_watch',$4,0,$5,
            CASE WHEN $6::text IS NOT NULL THEN 'trakt' END,$6) RETURNING id",
    )
    .bind(u)
    .bind(title)
    .bind(kind)
    .bind(kind.fixed_unit())
    .bind(year)
    .bind(id)
    .fetch_one(p)
    .await
    .unwrap()
}
#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn series_and_movies_arrive_linked_to_their_catalog() {
    let trakt = FakeTrakt::start().await;
    let (s, p, u, f) = fixture_with(trakt.catalog()).await;
    connect(&s, &p, u, &f).await;
    let [serie, old, new, linked, unknown] = std::array::from_fn(|_| new_work_id());
    on_trakt(&trakt, false, &serie, "Fundación", 2021);
    on_trakt(&trakt, true, &old, "Dune", 1984);
    on_trakt(&trakt, true, &new, "Dune", 2021);
    on_trakt(&trakt, false, &linked, "Vinculada", 2010);
    // Escrita a mano: es la de 2021, no la de 1984.
    let by_hand = screen_entry(&p, u, EntryType::Movie, "Dune", Some(2021), None).await;
    let known = screen_entry(&p, u, EntryType::Series, "V", None, Some(&linked)).await;
    // Ya se leyó el anime con la versión anterior, que no apuntaba las listas.
    let prior = json!({"all":"2026-01-01T00:00:00Z","anime":{"all":"a"}});
    sqlx::query("UPDATE simkl_connections SET activities=$2 WHERE user_id=$1")
        .bind(u)
        .bind(&prior)
        .execute(&p)
        .await
        .unwrap();
    {
        let mut fake = f.lock().unwrap();
        fake.activities = json!({"all":"2026-01-02T00:00:00Z","anime":{"all":"a"},"tv_shows":{"all":"s"},"movies":{"all":"m"}});
        fake.shows = json!({"shows":[
            screen_row(&serie, "Foundation", 2021, "watching", 7, 20),
            screen_row(&linked, "Linked", 2010, "completed", 12, 12),
            screen_row(&unknown, "Nadie la tiene", 2010, "watching", 1, 2),
        ]});
        fake.movies = json!({"movies":[
            screen_row(&old, "Dune", 1984, "completed", 0, 0),
            screen_row(&new, "Dune", 2021, "completed", 0, 0),
        ]});
        fake.calls.clear();
    }
    let view = serde_json::to_value(s.preview(&p, u).await.unwrap()).unwrap();
    let urls: Vec<_> = f
        .lock()
        .unwrap()
        .calls
        .iter()
        .map(|c| c.0.clone())
        .collect();
    assert_eq!(urls.len(), 3, "el anime no ha cambiado: {urls:?}");
    assert!(urls.iter().all(|url| !url.contains("date_from")));
    let created: Vec<_> = view["created"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| (&item["type"], &item["title"], &item["year"]))
        .collect();
    assert_eq!(
        json!(created),
        json!([["series", "Fundación", 2021], ["movie", "Dune", 1984]])
    );
    let conflicts = view["conflicts"].as_array().unwrap();
    assert_eq!(conflicts.len(), 2);
    assert_eq!(conflicts[0]["entry_id"], json!(known));
    assert_eq!(conflicts[1]["entry_id"], json!(by_hand));
    assert_eq!(conflicts[1]["simkl"]["progress"], 1);
    assert_eq!(view["skipped"][0]["reason"], "No se encontró en Trakt.");
    assert_eq!(view["remaining"], 0);

    let chosen = serde_json::from_value(json!({"use_simkl":[known, by_hand]})).unwrap();
    let result = s.import(&p, u, chosen).await.unwrap();
    assert_eq!(
        serde_json::to_value(result).unwrap(),
        json!({"created":2,"updated":2,"kept":0})
    );
    type Row = (
        String,
        String,
        String,
        i32,
        Option<i32>,
        Option<String>,
        String,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT title, type::text, status::text, current_progress::int, progress_total::int,
            external_id, progress_unit::text
        FROM entries WHERE user_id=$1 ORDER BY title, year",
    )
    .bind(u)
    .fetch_all(&p)
    .await
    .unwrap();
    let row =
        |title: &str, kind: &str, status: &str, seen, total, id: Option<&String>, unit: &str| {
            let text = |s: &str| s.to_owned();
            (
                text(title),
                text(kind),
                text(status),
                seen,
                total,
                id.cloned(),
                text(unit),
            )
        };
    assert_eq!(
        rows,
        [
            row(
                "Dune",
                "movie",
                "completed",
                1,
                Some(1),
                Some(&old),
                "views"
            ),
            row("Dune", "movie", "completed", 1, None, None, "views"),
            row(
                "Fundación",
                "series",
                "watching",
                7,
                Some(20),
                Some(&serie),
                "episodes"
            ),
            row(
                "V",
                "series",
                "completed",
                12,
                None,
                Some(&linked),
                "episodes"
            ),
        ]
    );

    // Leídas las tres, solo se pide lo que cambie.
    {
        let mut fake = f.lock().unwrap();
        fake.calls.clear();
        fake.activities["movies"]["all"] = json!("m2");
        fake.movies = json!({});
    }
    s.preview(&p, u).await.unwrap();
    let calls = &f.lock().unwrap().calls;
    assert_eq!(calls.len(), 2);
    assert!(calls[1].0.contains("/movies?date_from=2026-01-02"));
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn what_trakt_could_not_answer_is_asked_again_next_time() {
    let trakt = FakeTrakt::start().await;
    let (s, p, u, f) = fixture_with(trakt.catalog()).await;
    connect(&s, &p, u, &f).await;
    let id = new_work_id();
    on_trakt(&trakt, true, &id, "Alien", 1979);
    {
        let mut fake = f.lock().unwrap();
        fake.activities = json!({"all":"2026-01-02T00:00:00Z"});
        fake.items = json!({});
        fake.shows = json!({});
        fake.movies = json!({"movies":[screen_row(&id, "Alien", 1979, "watching", 0, 0)]});
    }
    *trakt.down.lock().unwrap() = true;
    let view = serde_json::to_value(s.preview(&p, u).await.unwrap()).unwrap();
    assert_eq!(
        (&view["remaining"], &view["skipped"]),
        (&json!(1), &json!([]))
    );

    *trakt.down.lock().unwrap() = false;
    f.lock().unwrap().calls.clear();
    let view = serde_json::to_value(s.preview(&p, u).await.unwrap()).unwrap();
    // Una película no se deja a medias.
    assert_eq!(view["created"][0]["state"]["status"], "plan_to_watch");
    let calls = &f.lock().unwrap().calls;
    assert_eq!(calls.len(), 2, "solo se repite la lista incompleta");
    assert!(calls[1].0.starts_with("/sync/all-items/movies?client_id"));
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn series_travel_by_season_and_movies_are_never_removed() {
    use EntryStatus::*;
    let trakt = FakeTrakt::start().await;
    let (s, p, u, f) = fixture_with(trakt.catalog()).await;
    let grant = connect(&s, &p, u, &f).await;
    let [serie, movie, late, strange] = std::array::from_fn(|_| new_work_id());
    trakt.show(&serie, "Serie", "ended", &[(3, 3), (4, 4)]);
    let mut item = FakeTrakt::item(&serie, "Serie", 2010, "ended");
    item["ids"]["imdb"] = json!(format!("tt{serie}"));
    trakt.set(&format!("/shows/{serie}"), item);
    on_trakt(&trakt, true, &movie, "Película", 2010);
    trakt.movie(&strange, "Sin id de IMDb", 2010);
    let serie_id = screen_entry(&p, u, EntryType::Series, "Serie", None, Some(&serie)).await;
    let movie_id = screen_entry(&p, u, EntryType::Movie, "Película", None, Some(&movie)).await;
    // Lo que ya había al activar el envío no viaja.
    s.configure(&p, u, SimklSettings { send_changes: true })
        .await
        .unwrap();
    f.lock().unwrap().calls.clear();
    s.send_user(&p, u, grant).await.unwrap();
    assert!(f.lock().unwrap().calls.is_empty());

    edit(&p, serie_id, Watching, 5, None).await;
    edit(&p, movie_id, Completed, 1, Some(9)).await;
    s.send_user(&p, u, grant).await.unwrap();
    {
        let fake = f.lock().unwrap();
        assert_eq!(fake.calls.len(), 1);
        let show = &fake.calls[0].1["shows"][0];
        assert_eq!(show["ids"], json!({"imdb": format!("tt{serie}")}));
        assert_eq!(show["use_tmdb_seasons"], true);
        assert_eq!(
            show["seasons"],
            json!([
                {"number":1,"episodes":[{"number":1},{"number":2},{"number":3}]},
                {"number":2,"episodes":[{"number":1},{"number":2}]},
            ])
        );
        let film = &fake.calls[0].1["movies"][0];
        assert_eq!(film["ids"], json!({"imdb": format!("tt{movie}")}));
        assert_eq!(
            (&film["status"], &film["rating"]),
            (&json!("completed"), &json!(9))
        );
        assert!(film.get("episodes").is_none() && film.get("seasons").is_none());
    }

    f.lock().unwrap().calls.clear();
    edit(&p, serie_id, Watching, 4, None).await;
    edit(&p, movie_id, PlanToWatch, 0, Some(9)).await;
    s.send_user(&p, u, grant).await.unwrap();
    {
        let fake = f.lock().unwrap();
        let removed = &fake.calls[0].1;
        assert!(fake.calls[0].0.starts_with("/sync/history/remove"));
        assert_eq!(
            removed["shows"][0]["seasons"],
            json!([{"number":2,"episodes":[{"number":2}]}])
        );
        assert!(removed.get("movies").is_none());
        assert!(fake.calls[1].0.starts_with("/sync/add-to-list"));
        assert_eq!(fake.calls[1].1["movies"][0]["to"], "plantowatch");
        assert_eq!(fake.calls.len(), 2);
    }

    // Sin id de IMDb no hay forma de nombrarla: se avisa y no se repite.
    let nameless = screen_entry(&p, u, EntryType::Movie, "Rara", None, Some(&strange)).await;
    edit(&p, nameless, Dropped, 0, None).await;
    f.lock().unwrap().calls.clear();
    s.send_user(&p, u, grant).await.unwrap();
    assert_eq!(status(&p, u, true).await.unwrap().unsent, 1);
    assert!(f.lock().unwrap().calls.is_empty());
    // Si Trakt no contesta, se espera a que lo haga.
    let waiting = screen_entry(&p, u, EntryType::Movie, "Luego", None, Some(&late)).await;
    edit(&p, waiting, Dropped, 0, None).await;
    *trakt.down.lock().unwrap() = true;
    s.send_user(&p, u, grant).await.unwrap();
    assert_eq!(db::pending(&p, u).await.unwrap().len(), 1);
    assert_eq!(status(&p, u, true).await.unwrap().unsent, 1);
    sqlx::query("DELETE FROM entries WHERE id=$1")
        .bind(waiting)
        .execute(&p)
        .await
        .unwrap();

    f.lock().unwrap().not_found = json!([{"ids":{"imdb":format!("tt{movie}")},"to":"dropped"}]);
    edit(&p, movie_id, Dropped, 0, Some(9)).await;
    s.send_user(&p, u, grant).await.unwrap();
    assert_eq!(status(&p, u, true).await.unwrap().unsent, 2);
    assert!(db::pending(&p, u).await.unwrap().is_empty());
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn a_title_that_could_be_two_works_is_left_for_the_person() {
    let trakt = FakeTrakt::start().await;
    let (s, p, u, f) = fixture_with(trakt.catalog()).await;
    connect(&s, &p, u, &f).await;
    let [old, new] = std::array::from_fn(|_| new_work_id());
    on_trakt(&trakt, true, &old, "Dune", 1984);
    on_trakt(&trakt, true, &new, "Dune", 2021);
    let mine = screen_entry(&p, u, EntryType::Movie, "Dune", None, None).await;
    {
        let mut fake = f.lock().unwrap();
        fake.activities = json!({"all":"2026-01-02T00:00:00Z"});
        fake.items = json!({});
        fake.shows = json!({});
        fake.movies = json!({"movies":[
            screen_row(&old, "Dune", 1984, "completed", 0, 0),
            screen_row(&new, "Dune", 2021, "completed", 0, 0),
        ]});
    }
    let view = serde_json::to_value(s.preview(&p, u).await.unwrap()).unwrap();
    assert_eq!(view["skipped"].as_array().unwrap().len(), 2);
    assert_eq!(
        (&view["conflicts"], &view["created"]),
        (&json!([]), &json!([]))
    );

    // Al decir cuál es, la otra se puede añadir.
    sqlx::query("UPDATE entries SET external_source='trakt', external_id=$2 WHERE id=$1")
        .bind(mine)
        .bind(&new)
        .execute(&p)
        .await
        .unwrap();
    let view = serde_json::to_value(s.preview(&p, u).await.unwrap()).unwrap();
    assert_eq!(view["conflicts"][0]["external_id"], json!(new));
    assert_eq!(view["created"][0]["external_id"], json!(old));
}

#[tokio::test]
#[ignore = "Requiere PostgreSQL desechable"]
async fn episodes_trakt_did_not_know_travel_when_it_does() {
    use EntryStatus::*;
    let trakt = FakeTrakt::start().await;
    let (s, p, u, f) = fixture_with(trakt.catalog()).await;
    let grant = connect(&s, &p, u, &f).await;
    let id = new_work_id();
    let publish = |seasons: &[(u64, u64)]| {
        trakt.show(&id, "Serie", "returning series", seasons);
        let mut item = FakeTrakt::item(&id, "Serie", 2010, "returning series");
        item["ids"]["imdb"] = json!(format!("tt{id}"));
        trakt.set(&format!("/shows/{id}"), item);
    };
    publish(&[(3, 3)]);
    let entry = screen_entry(&p, u, EntryType::Series, "Serie", None, Some(&id)).await;
    s.configure(&p, u, SimklSettings { send_changes: true })
        .await
        .unwrap();
    f.lock().unwrap().calls.clear();
    edit(&p, entry, Completed, 5, None).await;
    s.send_user(&p, u, grant).await.unwrap();
    s.send_user(&p, u, grant).await.unwrap();
    {
        let fake = f.lock().unwrap();
        assert_eq!(fake.calls.len(), 1, "lo que falta no se repite");
        assert_eq!(fake.calls[0].1["shows"][0]["status"], "watching");
    }
    let ago = "UPDATE entries SET updated_at=now()-interval '11 minutes' WHERE id=$1";
    sqlx::query(ago).bind(entry).execute(&p).await.unwrap();
    assert_eq!(status(&p, u, true).await.unwrap().unsent, 1);

    publish(&[(3, 3), (2, 2)]);
    sqlx::query("UPDATE works SET fetched_at=now()-interval '2 days' WHERE external_id=$1")
        .bind(&id)
        .execute(&p)
        .await
        .unwrap();
    s.send_user(&p, u, grant).await.unwrap();
    {
        let fake = f.lock().unwrap();
        assert_eq!(fake.calls.len(), 2);
        let show = &fake.calls[1].1["shows"][0];
        assert_eq!(show["status"], "completed");
        assert_eq!(
            show["seasons"],
            json!([{"number":2,"episodes":[{"number":1},{"number":2}]}])
        );
    }
    assert_eq!(status(&p, u, true).await.unwrap().unsent, 0);
    assert!(db::pending(&p, u).await.unwrap().is_empty());
}

#[test]
fn everybody_shares_the_same_lookups() {
    let lookups = Lookups::default();
    let now = tokio::time::Instant::now();
    assert_eq!(lookups.take(now, 200), 200);
    assert_eq!(lookups.take(now, 200), 100);
    assert_eq!(lookups.take(now, 200), 0);
    assert_eq!(lookups.take(now + Duration::from_secs(301), 200), 200);
}
