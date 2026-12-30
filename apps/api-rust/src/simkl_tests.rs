use super::*;
use crate::support_tests::{database, new_user, serve};
use axum::{Json, Router, body::Bytes, extract::State, http::Uri};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Fake {
    calls: Vec<(String, Value)>,
    challenge: String,
    activities: Value,
    items: Value,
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
        "/sync/ratings/anime" => f.ratings.clone(),
        "/anilist" => {
            json!({"data":{"Page":{"media":[{"id":4,"idMal":44,"title":{"english":"Cuatro"},"episodes":12,"season":"FALL","seasonYear":2020,"genres":["Drama"],"status":"FINISHED","coverImage":{"large":"https://example.invalid/a"}}]}}})
        }
        _ => json!({"not_found":{"shows":f.not_found}}),
    };
    (StatusCode::OK, Json(value))
}
async fn fixture() -> (Simkl, PgPool, Uuid, Shared) {
    let fake = Shared::default();
    let base = serve(Router::new().fallback(handle).with_state(fake.clone())).await;
    let service = Simkl {
        catalog: AniListClient {
            url: format!("{base}/anilist"),
        },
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
