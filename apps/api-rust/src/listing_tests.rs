use super::*;
use crate::{
    discover_fixtures::{FakeOrigin, Reply, anime, manga},
    external_search::CatalogSettings,
    support_tests::database,
};
use serde_json::json;

fn catalog_at(origin: &FakeOrigin) -> ExternalSearchService {
    ExternalSearchService::new(CatalogSettings {
        anilist_url: origin.url.clone(),
        igdb_base_url: origin.url.clone(),
        twitch_token_url: format!("{}/token", origin.url),
        igdb_client_id: "fixture".into(),
        igdb_client_secret: "fixture".into(),
        trakt_url: origin.url.clone(),
        trakt_client_id: "fixture".into(),
        ..Default::default()
    })
}
fn query(value: Value) -> ListingQuery {
    serde_json::from_value(value).unwrap()
}
fn response(media: Vec<Value>, more: bool) -> Reply {
    Reply::Json(
        json!({"data":{"Page":{"pageInfo":{"hasNextPage":more,"total":5000},"media":media}}}),
    )
}
#[test]
fn rejects_invalid_periods_and_genres() {
    for v in [
        json!({"type":"movie","year":2025,"genre":"reality"}),
        json!({"type":"game","year":2025,"genre":"mecha"}),
        json!({"type":"anime","year":2025,"month":9,"season":"summer"}),
        json!({"type":"series","year":2025,"month":13}),
        json!({"type":"anime","year":1949}),
        json!({"type":"game","year":9999}),
    ] {
        assert!(matches!(query(v).validate(1), Err(ApiError::Invalid(_))))
    }
    let q = query(json!({"type":"series","year":1950,"genre":"reality"}));
    assert!(q.validate(50).is_ok());
    assert!(q.validate(0).is_err());
    assert!(q.validate(51).is_err());
}

#[tokio::test]
async fn anilist_rate_limit_covers_other_periods_and_types() {
    let origin = FakeOrigin::start(Reply::Status(429, Some("720"))).await;
    let c = catalog_at(&origin);
    let db = PgPool::connect_lazy("postgres://localhost").unwrap();
    for kind in ["anime", "manga"] {
        let q = query(json!({"type":kind,"year":2025}));
        assert!(matches!(
            c.listing(&db, Uuid::nil(), &q, 1).await,
            Err(ApiError::Unavailable(_))
        ));
    }
    assert_eq!(origin.count(), 1);
    assert!(c.listings.pause.lock().unwrap().unwrap() > Instant::now() + Duration::from_secs(700));
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn anilist_paginates_by_48_and_distinguishes_month_from_season() {
    let db = database().await;
    let origin = FakeOrigin::start(response(
        (1..=48)
            .map(|id| anime(id, "Obra", 1, Some(84), &["Drama"]))
            .collect(),
        true,
    ))
    .await;
    let c = catalog_at(&origin);
    let q = query(json!({"type":"anime","year":2026,"season":"fall","genre":"drama"}));
    for page in 1..=4 {
        let result = c.listing(&db, Uuid::nil(), &q, page).await.unwrap();
        assert_eq!(result.items.len(), 12);
        assert_eq!(
            result.items[0].external_id,
            Some(((page - 1) * 12 + 1).to_string())
        );
        assert_eq!(result.items[0].score, Some(8.4));
        assert_eq!(result.items[0].progress_total, Some(12.));
        assert!(result.has_more);
    }
    assert_eq!(origin.count(), 1);
    origin.set(response(vec![anime(49, "Final", 1, None, &[])], false));
    let end = c.listing(&db, Uuid::nil(), &q, 5).await.unwrap();
    assert!(!end.has_more);
    assert_eq!(end.items[0].external_id.as_deref(), Some("49"));
    let requests = origin.bodies();
    for text in [
        "perPage: 48",
        "season: FALL",
        "seasonYear: 2026",
        "genre_in:",
        "isAdult: false",
        "POPULARITY_DESC",
    ] {
        assert!(requests[0].contains(text));
    }
    assert!(requests[1].contains("page: 2"));
    origin.set(response(vec![manga(2, "Manga")], false));
    for kind in ["anime", "manga"] {
        let q = query(json!({"type":kind,"year":2025,"month":9}));
        let result = c.listing(&db, Uuid::nil(), &q, 1).await.unwrap();
        let body = origin.bodies().pop().unwrap();
        assert!(
            body.contains("startDate_greater: 20250831")
                && body.contains("startDate_lesser: 20251001")
        );
        if kind == "manga" {
            assert!(body.contains("format_in: [MANGA, ONE_SHOT]"));
            assert_eq!(result.items[0].progress_total, Some(120.));
        }
    }
}

#[tokio::test]
async fn games_use_madrid_dates_and_distinguish_themes_and_genres() {
    let origin=FakeOrigin::start(Reply::Json(json!([{"id":7,"name":"Juego","total_rating":92,"cover":{"image_id":"foto"},"genres":[{"name":"Puzzle"}]}]))).await;
    let c = catalog_at(&origin);
    for (genre, filter) in [("horror", "themes = (19)"), ("puzzle", "genres = (9)")] {
        let q = query(json!({"type":"game","year":2025,"month":9,"genre":genre}));
        let Batch::Ready(rows, false) = c.games_batch(&q, 2).await.unwrap() else {
            panic!()
        };
        assert_eq!(rows[0].score, Some(9.2));
        assert_eq!(rows[0].genres, ["Puzzle"]);
        assert!(rows[0].cover_url.as_ref().unwrap().ends_with("foto.jpg"));
        let body = origin.bodies().pop().unwrap();
        for text in [
            filter,
            "first_release_date >= 1756677600",
            "first_release_date < 1759269600",
            "offset 48",
            "sort total_rating_count desc",
            "version_parent = null",
            "game_type = (0,8,9,10)",
        ] {
            assert!(body.contains(text), "{body}")
        }
    }
}

#[tokio::test]
async fn trakt_merges_months_excludes_anime_and_translates_only_visible_titles() {
    let mut shows:Vec<_>=(1..=14).map(|i|json!({"show":{"ids":{"trakt":i},"title":format!("Serie {i}"),"year":2025,"genres":["science-fiction"],"votes":i,"rating":8.7,"images":{"poster":["a"]}}})).collect();
    for genre in ["anime", "donghua"] {
        shows.push(json!({"show":{"ids":{"trakt":42},"genres":[genre],"votes":999}}))
    }
    let origin = FakeOrigin::start(Reply::Json(json!(shows))).await;
    let c = catalog_at(&origin);
    let q = query(json!({"type":"series","year":2025,"season":"summer","genre":"sci-fi"}));
    let (items, more) = c.screen_page(&q, 0).await.unwrap();
    assert!(more);
    assert_eq!(items.len(), 12);
    assert_eq!(items[0].title, "Serie 14");
    assert_eq!(items[0].genres, ["Sci-Fi"]);
    assert_eq!(items[0].score, Some(8.7));
    assert!(items[0].cover_url.is_some());
    let paths = origin.paths();
    assert_eq!(
        paths
            .iter()
            .filter(|p| p.contains("/translations/es"))
            .count(),
        12
    );
    assert!(paths.iter().any(
        |p| p == "/calendars/all/shows/new/2025-09-01/30?extended=full&genres=science-fiction"
    ));
    assert_eq!(c.screen_page(&q, 12).await.unwrap().0.len(), 2);
    origin.set(Reply::Json(
        json!([{"ids":{"trakt":30},"title":"Película","available_translations":[]}]),
    ));
    let q = query(json!({"type":"movie","year":2025}));
    let (movies, more) = c.screen_page(&q, 0).await.unwrap();
    assert!(!more);
    assert_eq!(movies[0].title, "Película");
    assert!(
        origin
            .paths()
            .last()
            .unwrap()
            .contains("/movies/popular?years=2025&limit=48&page=1")
    );
}

#[test]
fn old_queries_and_collection_filters() {
    let old = query(
        json!({"source":"catalog","type":"anime","year":2025,"season":"winter","month":null,"genre":null}),
    );
    assert!(old.status.is_none());
    assert!(old.validate(1).is_ok());
    for v in [
        json!({"type":"anime"}),
        json!({"type":"anime","year":2025,"status":"completed"}),
        json!({"source":"collection","type":"anime","season":"winter"}),
        json!({"source":"collection","type":"game","season":"winter","year":2025}),
        json!({"source":"collection","type":"anime","month":1}),
        json!({"source":"collection","type":"anime","genre":"action"}),
    ] {
        assert!(matches!(query(v).validate(1), Err(ApiError::Invalid(_))));
    }
}

#[tokio::test]
#[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
async fn candidates_use_source_order_prefer_exact_titles_and_report_outages() {
    let db = database().await;
    let mut film = anime(4, "Your Name.", 1, None, &[]);
    film["title"]["romaji"] = json!("Kimi no Na wa.");
    let origin = FakeOrigin::start(response(
        vec![
            anime(1, "Zeta", 1, None, &[]),
            anime(2, "Ámbar", 1, None, &[]),
            anime(3, "Beta", 1, None, &[]),
            film,
        ],
        false,
    ))
    .await;
    let c = catalog_at(&origin);
    let candidate = |title: &str, year: i32| json!({"type":"anime","title":title,"year":year});
    let find = async |v: Value| find_work(&c, &db, Uuid::nil(), &v).await.unwrap();
    for bad in [
        json!([]),
        json!([{"type":"anime","title":"Sin año"}]),
        json!(vec![candidate("A", 2026); 4]),
    ] {
        let (_, items) = find(json!({"candidates":bad})).await;
        assert!(items.is_empty());
    }
    assert_eq!(origin.count(), 0);
    let (_,items)=find(json!({"candidates":[candidate("La leyenda de Zeta",2025),candidate("AMBAR",2000),candidate("Beta",2026)]})).await;
    assert_eq!(
        items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(),
        ["Zeta", "Ámbar", "Beta"]
    );
    let (text, items) = find(json!({"candidates":[candidate("Inventada",2026)]})).await;
    assert!(items.is_empty() && text.contains("No se han encontrado"));
    // El nombre japonés también vale, aunque la tarjeta enseñe el inglés.
    let (_, items) = find(json!({"candidates":[candidate("Kimi no na wa",2000)]})).await;
    assert_eq!(items[0].title, "Your Name.");
    origin.set(Reply::Status(400, None));
    for _ in 0..2 {
        let (text, items) = find(json!({"candidates":[candidate("Otra",2026)]})).await;
        assert!(items.is_empty() && text.contains("catálogo no responde"));
    }
    assert_eq!(origin.count(), 6);
}

#[tokio::test]
async fn releases_are_this_month_or_the_next_and_do_not_ask_trakt_on_every_visit() {
    let show = |id: i32| json!({"show":{"ids":{"trakt":id},"title":format!("Serie {id}"),"year":2026,"genres":["drama"],"votes":id,"images":{"poster":["a"]}}});
    let origin = FakeOrigin::start(Reply::Json(json!([show(1), show(2)]))).await;
    let c = catalog_at(&origin);
    // 23:30 UTC del 30 de noviembre: en Madrid ya es diciembre, y el mes que viene, otro año.
    let now = "2026-11-30T23:30:00Z".parse().unwrap();
    let ask = async |kind, period| {
        serde_json::to_value(c.releases(kind, period, now).await.unwrap()).unwrap()
    };
    let body = ask(EntryType::Series, SeasonPeriod::Current).await;
    assert_eq!(body["items"][0]["title"], "Serie 2");
    assert_eq!(body["items"][0]["external_source"], "trakt");
    assert!(body["items"][0]["entry_id"].is_null());
    assert!(
        origin
            .paths()
            .iter()
            .any(|p| p.starts_with("/calendars/all/shows/new/2026-12-01/31?"))
    );
    // Los títulos que Trakt no sabe traducir tampoco se vuelven a pedir.
    let calls = origin.count();
    for _ in 0..3 {
        ask(EntryType::Series, SeasonPeriod::Current).await;
    }
    assert_eq!(origin.count(), calls);

    origin.set(Reply::Json(json!([])));
    let body = ask(EntryType::Movie, SeasonPeriod::Next).await;
    assert_eq!(body["items"], json!([]));
    assert!(
        origin
            .paths()
            .last()
            .unwrap()
            .starts_with("/calendars/all/movies/2027-01-01/31?")
    );
}

#[tokio::test]
async fn releases_report_an_outage_and_only_admit_series_and_movies() {
    let origin = FakeOrigin::start(Reply::Status(500, None)).await;
    let c = catalog_at(&origin);
    for _ in 0..2 {
        assert!(matches!(
            c.releases(EntryType::Movie, SeasonPeriod::Current, Utc::now())
                .await,
            Err(ApiError::Unavailable(_))
        ));
    }
    assert_eq!(
        origin.count(),
        1,
        "tras un fallo se espera antes de insistir"
    );
    assert_eq!(screen_type(Some("movie")).unwrap(), EntryType::Movie);
    for other in [None, Some("anime"), Some("game"), Some("")] {
        assert!(matches!(screen_type(other), Err(ApiError::Invalid(_))));
    }
}
