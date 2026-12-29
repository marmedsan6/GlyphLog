//! Ficha completa: caché compartida, fuentes caídas, vínculo con el catálogo y totales que crecen.

use std::sync::{
    Arc,
    atomic::{AtomicU16, AtomicU32, AtomicUsize, Ordering},
};

use axum::routing::post;

use super::*;
use crate::{
    auth::JwtVerifier,
    details_service::{self, CatalogLink},
    error::ApiError,
    external_search::{CatalogSettings, ExternalSearchService},
};

/// AniList falso: cuenta las llamadas y permite cambiar el estado y el número de episodios.
struct FakeAniList {
    url: String,
    hits: Arc<AtomicUsize>,
    status: Arc<AtomicU16>,
    episodes: Arc<AtomicU32>,
}

impl FakeAniList {
    async fn start() -> Self {
        let hits = Arc::new(AtomicUsize::new(0));
        let status = Arc::new(AtomicU16::new(200));
        let episodes = Arc::new(AtomicU32::new(12));
        let state = (hits.clone(), status.clone(), episodes.clone());
        let url = serve(Router::new().route(
            "/",
            post(move |Json(body): Json<Value>| {
                let (hits, status, episodes) = state.clone();
                async move {
                    hits.fetch_add(1, Ordering::Relaxed);
                    let id = &body["variables"]["id"];
                    let media = json!({
                        "type": "ANIME", "siteUrl": format!("https://anilist.co/anime/{id}"), "status": "RELEASING",
                        "episodes": episodes.load(Ordering::Relaxed), "averageScore": 90,
                        "season": "FALL", "seasonYear": 2023, "genres": ["Drama"],
                        "coverImage": {"large": "https://s4.anilist.co/c.jpg"},
                        "relations": {"edges": [
                            {"relationType": "SEQUEL", "node": {"id": 182255, "type": "ANIME",
                                "title": {"english": "Frieren 2", "romaji": "Sousou no Frieren 2"}}},
                            {"relationType": "SOURCE", "node": {"id": 118586, "type": "MANGA",
                                "title": {"english": "Frieren", "romaji": "Sousou no Frieren"}}},
                            {"relationType": "SIDE_STORY", "node": {"id": 9, "type": "ANIME",
                                "title": {"english": "Corto", "romaji": null}}}
                        ]}
                    });
                    let status = StatusCode::from_u16(status.load(Ordering::Relaxed)).unwrap();
                    (status, Json(json!({"data": {"Media": media}})))
                }
            }),
        ))
        .await;
        Self {
            url,
            hits,
            status,
            episodes,
        }
    }

    /// Servicio nuevo cada vez: así no arrastra la pausa de un minuto tras un fallo.
    fn catalog(&self) -> ExternalSearchService {
        ExternalSearchService::new(CatalogSettings {
            anilist_url: self.url.clone(),
            ..CatalogSettings::default()
        })
    }
}

fn verifier() -> JwtVerifier {
    JwtVerifier::new(KEY, Algorithm::HS256)
}

/// La base se comparte entre pruebas: cada una usa una obra distinta.
fn new_work_id() -> String {
    (Uuid::new_v4().as_u128() % 2_000_000_000).to_string()
}

async fn anime(api: &Api, user: &Session, title: &str, external: Option<&str>) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO entries (id, user_id, title, type, status, progress_unit, progress_total,
            current_progress, external_source, external_id)
         VALUES ($1, $2, $3, 'anime', 'watching', 'episodes', 12, 3,
            CASE WHEN $4::text IS NULL THEN NULL ELSE 'anilist' END, $4)",
    )
    .bind(id)
    .bind(user.id)
    .bind(title)
    .bind(external)
    .execute(&api.db)
    .await
    .unwrap();
    id
}

async fn details(
    api: &Api,
    user: &Session,
    catalog: &ExternalSearchService,
    entry: Uuid,
) -> Result<Value, ApiError> {
    details_service::entry_details(&api.db, &verifier(), &user.token, catalog, Ok(entry))
        .await
        .map(|details| serde_json::to_value(details).unwrap())
}

async fn age(api: &Api, work: &str) {
    sqlx::query("UPDATE works SET fetched_at = now() - interval '2 days' WHERE external_id = $1")
        .bind(work)
        .execute(&api.db)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_work_is_downloaded_once_for_every_user_and_marks_what_each_one_has() {
    let api = Api::start().await;
    let (anilist, work) = (FakeAniList::start().await, new_work_id());
    let (user, other) = (api.session().await, api.session().await);
    let entry = anime(&api, &user, "Frieren", Some(&work)).await;
    let sequel = anime(&api, &user, "Con otro nombre", Some("182255")).await;
    let by_title = anime(&api, &user, "  CORTO ", None).await;
    let theirs = anime(&api, &other, "Frieren", Some(&work)).await;
    let catalog = anilist.catalog();

    let mine = details(&api, &user, &catalog, entry).await.unwrap();
    assert_eq!(mine["overview"]["attribution"]["source"], "anilist");
    assert_eq!(mine["overview"]["total"], 12);
    assert_eq!(mine["ratings"][0]["provider"], "anilist");
    assert_eq!(mine["unavailable"], json!([]));
    let related = &mine["related"]["items"];
    assert_eq!(related[0]["entry_id"], sequel.to_string());
    assert_eq!(related[0]["entry_status"], "watching");
    assert!(
        related[1]["entry_id"].is_null(),
        "el manga no es el anime del mismo título"
    );
    assert_eq!(related[2]["entry_id"], by_title.to_string());

    let others = details(&api, &other, &catalog, theirs).await.unwrap();
    assert!(others["related"]["items"][0]["entry_id"].is_null());
    assert_eq!(anilist.hits.load(Ordering::Relaxed), 1);
    assert!(matches!(
        details(&api, &other, &catalog, entry).await,
        Err(ApiError::NotFound)
    ));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_anime_turned_into_a_manga_loses_the_work_but_not_the_shared_copy() {
    let api = Api::start().await;
    let (anilist, work) = (FakeAniList::start().await, new_work_id());
    let (user, other) = (api.session().await, api.session().await);
    let changed = anime(&api, &user, "Ahora es manga", Some(&work)).await;
    let intact = anime(&api, &other, "Frieren", Some(&work)).await;
    sqlx::query("UPDATE entries SET type = 'manga', progress_unit = 'chapters' WHERE id = $1")
        .bind(changed)
        .execute(&api.db)
        .await
        .unwrap();
    let catalog = anilist.catalog();

    let manga = details(&api, &user, &catalog, changed).await.unwrap();
    assert!(manga["overview"].is_null());
    assert_eq!(
        manga["unavailable"],
        json!([]),
        "se puede volver a vincular"
    );
    let link = CatalogLink::parse(json!({"external_id": work}));
    let linked = details_service::link(
        &api.db,
        &verifier(),
        &user.token,
        &catalog,
        link.map(|link| (changed, link)),
    )
    .await;
    assert!(matches!(linked, Err(ApiError::Missing(_))));

    let anime = details(&api, &other, &catalog, intact).await.unwrap();
    assert_eq!(anime["overview"]["total"], 12);
    assert_eq!(anilist.hits.load(Ordering::Relaxed), 1);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_outage_shows_what_was_saved_or_leaves_the_blocks_out() {
    let api = Api::start().await;
    let (anilist, work) = (FakeAniList::start().await, new_work_id());
    let user = api.session().await;
    let entry = anime(&api, &user, "Frieren", Some(&work)).await;

    anilist.status.store(500, Ordering::Relaxed);
    let catalog = anilist.catalog();
    for _ in 0..2 {
        let empty = details(&api, &user, &catalog, entry).await.unwrap();
        assert_eq!(empty["unavailable"], json!(["anilist"]));
        assert!(empty["overview"].is_null());
    }
    assert_eq!(
        anilist.hits.load(Ordering::Relaxed),
        1,
        "no insiste en cada visita"
    );

    anilist.status.store(200, Ordering::Relaxed);
    details(&api, &user, &anilist.catalog(), entry)
        .await
        .unwrap();
    age(&api, &work).await;
    anilist.status.store(500, Ordering::Relaxed);
    let saved = details(&api, &user, &anilist.catalog(), entry)
        .await
        .unwrap();
    assert_eq!(saved["overview"]["total"], 12);
    assert_eq!(saved["unavailable"], json!([]));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn a_catalog_total_grows_alone_and_a_personal_one_stays() {
    let api = Api::start().await;
    let (anilist, work) = (FakeAniList::start().await, new_work_id());
    let user = api.session().await;
    let entry = anime(&api, &user, "Del catálogo", Some(&work)).await;
    let personal = anime(&api, &user, "Escrito a mano", Some(&work)).await;
    sqlx::query("UPDATE entries SET progress_total = 24 WHERE id = $1")
        .bind(personal)
        .execute(&api.db)
        .await
        .unwrap();
    let rows = "SELECT progress_total::int, updated_at FROM entries WHERE id = $1";
    let read = async |id: Uuid| -> (i32, chrono::DateTime<Utc>) {
        sqlx::query_as(rows)
            .bind(id)
            .fetch_one(&api.db)
            .await
            .unwrap()
    };
    let before = read(entry).await;

    details(&api, &user, &anilist.catalog(), entry)
        .await
        .unwrap();
    anilist.episodes.store(13, Ordering::Relaxed);
    age(&api, &work).await;
    details(&api, &user, &anilist.catalog(), entry)
        .await
        .unwrap();

    assert_eq!(
        read(entry).await,
        (13, before.1),
        "no cuenta como actividad"
    );
    assert_eq!(read(personal).await.0, 24);

    // Un catálogo que se corrige a la baja no recorta el seguimiento de nadie.
    anilist.episodes.store(2, Ordering::Relaxed);
    age(&api, &work).await;
    details(&api, &user, &anilist.catalog(), entry)
        .await
        .unwrap();
    assert_eq!(read(entry).await.0, 13);
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn linking_fills_only_what_was_missing() {
    let api = Api::start().await;
    let (anilist, work) = (FakeAniList::start().await, new_work_id());
    let (user, other) = (api.session().await, api.session().await);
    let entry = anime(&api, &user, "A mano", None).await;
    sqlx::query(
        "UPDATE entries SET year = 2001, progress_total = NULL, genres = 'null' WHERE id = $1",
    )
    .bind(entry)
    .execute(&api.db)
    .await
    .unwrap();
    let link = |session: &Session, id: &str| {
        let token = session.token.clone();
        let link = CatalogLink::parse(json!({"external_id": id}));
        let (catalog, db) = (anilist.catalog(), api.db.clone());
        async move {
            details_service::link(&db, &verifier(), &token, &catalog, link.map(|l| (entry, l)))
                .await
                .map(|entry| serde_json::to_value(entry).unwrap())
        }
    };

    assert!(matches!(link(&other, &work).await, Err(ApiError::NotFound)));
    let linked = link(&user, &work).await.unwrap();
    assert_eq!(linked["external_source"], "anilist");
    assert_eq!(linked["external_id"], work);
    assert_eq!(linked["title"], "A mano");
    assert_eq!(linked["year"], 2001);
    assert_eq!(linked["season"], "fall");
    assert_eq!(linked["genres"], json!(["Drama"]));
    assert_eq!(linked["cover_image"], "https://s4.anilist.co/c.jpg");
    assert_eq!(linked["progress_total"].as_f64(), Some(12.0));
    assert_eq!(linked["current_progress"].as_f64(), Some(3.0));

    anilist.status.store(404, Ordering::Relaxed);
    assert!(matches!(
        link(&user, &new_work_id()).await,
        Err(ApiError::Missing(_))
    ));
    anilist.status.store(500, Ordering::Relaxed);
    assert!(matches!(
        link(&user, &new_work_id()).await,
        Err(ApiError::Unavailable(_))
    ));
    for id in ["", "abc", "-1", "1; fields *"] {
        assert!(
            matches!(link(&user, id).await, Err(ApiError::Invalid(_))),
            "{id}"
        );
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn an_entry_without_catalog_has_empty_blocks_and_no_errors() {
    let api = Api::start().await;
    let user = api.session().await;
    let id = api.game(&user.token, "Escrito a mano").await;
    let (status, body) = api
        .get(&format!("/api/v1/entries/{id}/details"), &user.token)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body["overview"].is_null());
    assert_eq!(body["ratings"], json!([]));
    assert_eq!(body["unavailable"], json!([]));
}
