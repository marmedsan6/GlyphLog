use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    extract::{Path, RawQuery},
    http::{HeaderMap, StatusCode as Status, header::LOCATION},
    response::IntoResponse,
    routing::{get, post},
};

use super::*;
use crate::support_tests::serve;

fn anilist_media() -> Value {
    json!({
        "type": "ANIME", "idMal": 52991, "siteUrl": "https://anilist.co/anime/154587", "status": "RELEASING",
        "format": "TV", "source": "MANGA", "season": "FALL", "seasonYear": 2023,
        "episodes": 28, "chapters": null, "volumes": null, "duration": 24,
        "genres": ["Adventure", "Drama"], "averageScore": 90,
        "bannerImage": "https://s4.anilist.co/b.jpg",
        "coverImage": {"large": "https://s4.anilist.co/c.jpg"},
        "description": "An <i>elf</i> mage.\n<br><br>\nShe &amp; Fern. ~!Himmel dies.!~",
        "nextAiringEpisode": {"episode": 18, "airingAt": 1798560000},
        "studios": {"nodes": [{"name": "MADHOUSE"}]},
        "staff": {"edges": [
            {"role": "Director", "node": {"name": {"full": "Keiichirou Saitou"}}},
            {"role": "Story & Art", "node": {"name": {"full": "Kanehito Yamada"}}},
            {"role": "Translator (Spanish)", "node": {"name": {"full": "Alguien"}}}
        ]},
        "characters": {"edges": [
            {"node": {"name": {"full": "Frieren"}},
             "voiceActors": [{"name": {"full": "Atsumi Tanezaki"}}]},
            {"node": {"name": {"full": "Sin voz"}}, "voiceActors": []}
        ]},
        "trailer": {"id": "tR8YH0G67Rk", "site": "youtube"},
        "externalLinks": [
            {"site": "Twitter", "url": "https://twitter.com/x", "type": "SOCIAL", "isDisabled": false},
            {"site": "Crunchyroll", "url": "https://crunchyroll.com/a", "type": "STREAMING", "isDisabled": false},
            {"site": "Crunchyroll", "url": "https://crunchyroll.com/b", "type": "STREAMING", "isDisabled": false},
            {"site": "Netflix", "url": "https://netflix.com/a", "type": "STREAMING", "isDisabled": true},
            {"site": "Raro", "url": "javascript:alert(1)", "type": "STREAMING", "isDisabled": false}
        ],
        "relations": {"edges": [
            {"relationType": "SOURCE", "node": {"id": 118586, "type": "MANGA", "format": "MANGA",
                "title": {"english": "Frieren", "romaji": "Sousou no Frieren"},
                "startDate": {"year": 2020}, "chapters": null,
                "coverImage": {"large": "https://s4.anilist.co/m.jpg"}}},
            {"relationType": "CHARACTER", "node": {"id": 1, "type": "ANIME", "format": "ONA",
                "title": {"romaji": "Anuncio"}}},
            {"relationType": "OTHER", "node": {"id": 2, "type": "ANIME", "format": "MUSIC",
                "title": {"romaji": "Videoclip"}}}
        ]}
    })
}

#[test]
fn anilist_gives_every_block_of_an_anime() {
    let work = parse_anilist(&anilist_media());

    assert_eq!(
        work.synopsis.as_deref(),
        Some("An elf mage.\n\nShe & Fern.")
    );
    assert_eq!(
        (work.total, work.minutes, work.year),
        (Some(28), Some(24), Some(2023))
    );
    assert_eq!(work.season.as_deref(), Some("fall"));
    assert_eq!(work.airing, Some(Airing::Releasing));
    assert_eq!(work.next_episode.unwrap().number, 18);
    assert_eq!(work.studios, ["MADHOUSE"]);
    assert_eq!(work.directors, ["Keiichirou Saitou"]);
    assert_eq!(
        work.people.len(),
        1,
        "sin actor de voz no hay reparto que enseñar"
    );
    assert_eq!(work.people[0].role, "Frieren");
    assert_eq!((work.ratings[0].value, work.ratings[0].scale), (90.0, 100));
    let watch: Vec<&str> = work.watch.iter().map(|link| link.url.as_str()).collect();
    assert_eq!(watch, ["https://crunchyroll.com/a"]);
    assert_eq!(work.pages[0].url, "https://myanimelist.net/anime/52991");
    assert_eq!(
        work.trailer_url.as_deref(),
        Some("https://www.youtube.com/watch?v=tR8YH0G67Rk")
    );
    assert_eq!(
        work.related.len(),
        1,
        "ni cruces de personajes ni videoclips"
    );
    let source = &work.related[0];
    assert_eq!(
        (source.relation, source.kind),
        (Relation::Source, WorkKind::Manga)
    );
    assert_eq!(source.other_titles, ["Sousou no Frieren"]);
}

#[test]
fn a_manga_lists_its_authors_and_chapters() {
    let mut media = anilist_media();
    media["type"] = json!("MANGA");
    media["chapters"] = json!(140);
    let work = parse_anilist(&media);

    assert_eq!(work.total, Some(140));
    assert_eq!(work.people.len(), 1);
    assert_eq!(work.people[0].name, "Kanehito Yamada");
    assert_eq!(work.pages[0].url, "https://myanimelist.net/manga/52991");
}

#[test]
fn an_almost_empty_answer_is_still_a_work() {
    let media = json!({"type": "ANIME", "siteUrl": "https://anilist.co/anime/1"});
    let work = parse_anilist(&media);
    assert_eq!(
        work,
        Work {
            url: Some("https://anilist.co/anime/1".into()),
            kind: Some(WorkKind::Anime),
            ..Work::default()
        }
    );
}

#[tokio::test]
async fn anilist_tells_a_missing_work_from_an_outage() {
    for (status, body, expected) in [
        (
            404,
            json!({"errors": [{"status": 404}], "data": {"Media": null}}),
            Ok(Work::default()),
        ),
        (500, json!({}), Err(Unreachable)),
        (429, json!({}), Err(Unreachable)),
        (200, json!({"errors": [{"message": "x"}]}), Err(Unreachable)),
    ] {
        let app = Router::new().route(
            "/",
            post(move || async move { (Status::from_u16(status).unwrap(), Json(body)) }),
        );
        let client = AniListClient {
            url: serve(app).await,
            limited_until: Default::default(),
        };
        let work = client.work(&Client::new(), "1").await;
        assert_eq!(work, expected, "{status}");
    }
}

#[tokio::test]
async fn igdb_gives_hours_ratings_stores_and_the_best_known_of_the_series() {
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let seen = bodies.clone();
    let mut series: Vec<Value> = (0..30)
        .map(|n| json!({"id": 1000 + n, "name": format!("Hades {n}"), "first_release_date": 1_700_000_000 - n,
                        "total_rating_count": n}))
        .collect();
    series.push(
        json!({"id": 113112, "name": "Hades", "first_release_date": 1, "total_rating_count": 999}),
    );
    series.push(
        json!({"id": 5, "name": "Hades Deluxe", "first_release_date": 1,
                       "total_rating_count": 999, "version_parent": 113112}),
    );
    let game = json!([{
        "id": 113112, "name": "Hades", "url": "https://www.igdb.com/games/hades",
        "summary": "Defy the god of the dead.", "first_release_date": 1600300800,
        "genres": [{"name": "Indie"}], "game_modes": [{"name": "Single player"}],
        "platforms": [{"name": "Nintendo Switch"}], "cover": {"image_id": "co1"},
        "artworks": [{"image_id": "ar1"}], "rating": 89.285, "rating_count": 1811,
        "aggregated_rating": 93.529, "aggregated_rating_count": 17,
        "involved_companies": [
            {"developer": true, "publisher": true, "company": {"name": "Supergiant Games"}},
            {"developer": false, "publisher": true, "company": {"name": "Netflix"}}],
        "videos": [{"name": "Gameplay", "video_id": "a"}, {"name": "Launch Trailer", "video_id": "b"}],
        "websites": [{"type": 5, "url": "https://twitter.com/x"},
                     {"type": 13, "url": "https://store.steampowered.com/app/1145360"}],
        "external_games": [{"uid": "2000000", "external_game_source": 1},
                           {"uid": "1145360", "external_game_source": 1},
                           {"uid": "7", "external_game_source": 5}],
        "dlcs": [{"id": 1029, "name": "Hades 29"}],
        "collections": [{"games": series}]
    }]);
    let app = Router::new()
        .route(
            "/token",
            post(|| async { Json(json!({"access_token": "t", "expires_in": 7200})) }),
        )
        .route(
            "/games",
            post(move |body: String| async move {
                seen.lock().unwrap().push(body);
                Json(game)
            }),
        )
        .route(
            "/game_time_to_beats",
            post(|| async {
                Json(json!([{"hastily": 139240, "normally": 246840, "completely": 0}]))
            }),
        );
    let base = serve(app).await;
    let client = IgdbClient::new(&base, format!("{base}/token"), "c".into(), "s".into());

    let work = client
        .work(&Client::new(), "113112", &Work::default())
        .await
        .unwrap();

    let hours = work.hours.unwrap();
    assert_eq!(
        (hours.story, hours.extras, hours.complete),
        (Some(38.7), Some(68.6), None)
    );
    let ratings: Vec<_> = work
        .ratings
        .iter()
        .map(|r| (r.provider, r.value, r.votes))
        .collect();
    assert_eq!(
        ratings,
        [
            (RatingProvider::IgdbCritics, 93.5, Some(17)),
            (RatingProvider::IgdbUsers, 89.3, Some(1811)),
        ]
    );
    assert_eq!(work.steam_id, Some(1145360), "el juego, no la demo");
    assert_eq!(work.publishers, ["Supergiant Games", "Netflix"]);
    assert_eq!(work.watch.len(), 1);
    assert!(work.trailer_url.unwrap().ends_with("=b"));
    assert_eq!(
        work.related.len(),
        MAX_SERIES,
        "la expansión ya estaba en la saga"
    );
    assert_eq!(work.related[0].relation, Relation::Dlc);
    assert!(
        work.related
            .iter()
            .all(|item| item.title != "Hades" && item.title != "Hades Deluxe")
    );
    assert!(bodies.lock().unwrap()[0].ends_with("where id = 113112;"));
}

#[tokio::test]
async fn igdb_without_playtimes_keeps_the_known_ones_and_the_rest_of_the_work() {
    let app = Router::new()
        .route(
            "/token",
            post(|| async { Json(json!({"access_token": "t", "expires_in": 7200})) }),
        )
        .route(
            "/games",
            post(|| async {
                Json(json!([{"id": 1, "name": "Hades", "url": "https://www.igdb.com/games/hades"}]))
            }),
        )
        .route(
            "/game_time_to_beats",
            post(|| async { Status::INTERNAL_SERVER_ERROR }),
        );
    let base = serve(app).await;
    let client = IgdbClient::new(&base, format!("{base}/token"), "c".into(), "s".into());
    let hours = Some(PlayHours {
        story: Some(20.0),
        extras: None,
        complete: None,
    });
    let known = Work {
        hours,
        ..Work::default()
    };

    let work = client.work(&Client::new(), "1", &known).await.unwrap();

    assert!(work.url.is_some());
    assert_eq!(work.hours, hours);
}

/// Simkl falso. Anota las rutas pedidas y con qué datos se identifica la aplicación.
async fn simkl(location: &'static str) -> (SimklClient, Arc<Mutex<Vec<String>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let (redirects, details) = (calls.clone(), calls.clone());
    let app = Router::new()
        .route(
            "/redirect",
            get(move |RawQuery(query): RawQuery, headers: HeaderMap| async move {
                assert!(headers.contains_key("user-agent"));
                redirects.lock().unwrap().push(format!("redirect?{}", query.unwrap()));
                (Status::MOVED_PERMANENTLY, [(LOCATION, location)]).into_response()
            }),
        )
        .route(
            "/anime/{id}",
            get(move |Path(id): Path<String>, headers: HeaderMap| async move {
                assert!(!headers.contains_key("authorization"));
                details.lock().unwrap().push(format!("anime/{id}"));
                Json(json!({
                    "ids": {"simkl": 1990194, "slug": "sousou-no-frieren", "imdb": "tt22248376"},
                    "ratings": {"simkl": {"rating": 8.9, "votes": 9000},
                                "mal": {"rating": 9.3, "votes": 700000, "rank": 1}}
                }))
            }),
        );
    let client = SimklClient {
        base_url: serve(app).await,
        client_id: "id".into(),
    };
    (client, calls)
}

fn without_redirects() -> Client {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
}

#[tokio::test]
async fn simkl_finds_the_anime_by_its_anilist_id_only_once() {
    let (client, calls) = simkl("https://simkl.com/anime/1990194/sousou-no-frieren").await;
    let http = without_redirects();

    let work = client
        .work(&http, WorkKind::Anime, "154587", None)
        .await
        .unwrap();
    assert_eq!(
        work.url.as_deref(),
        Some("https://simkl.com/anime/1990194/sousou-no-frieren")
    );
    let ratings: Vec<_> = work.ratings.iter().map(|r| (r.provider, r.value)).collect();
    assert_eq!(
        ratings,
        [
            (RatingProvider::MyAnimeList, 9.3),
            (RatingProvider::Simkl, 8.9)
        ]
    );
    assert_eq!(work.pages[0].url, "https://www.imdb.com/title/tt22248376/");

    client
        .work(&http, WorkKind::Anime, "154587", work.simkl_id)
        .await
        .unwrap();
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 3, "la segunda vez no pasa por /redirect");
    for part in [
        "client_id=id",
        "app-name=",
        "app-version=",
        "anilist=154587",
    ] {
        assert!(calls[0].contains(part), "{part}: {}", calls[0]);
    }
}

#[tokio::test]
async fn simkl_without_the_anime_is_an_empty_work() {
    let (client, calls) = simkl("https://simkl.com/search/?q=x").await;
    let work = client
        .work(&without_redirects(), WorkKind::Anime, "1", None)
        .await;
    assert_eq!(work, Ok(Work::default()));
    assert_eq!(calls.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn steam_shows_the_share_of_positive_reviews() {
    for (total, positive, expected) in [(144042, 141705, Some(98.0)), (0, 0, None)] {
        let app = Router::new().route(
            "/IUserReviewsService/GetAppReviews/v1/",
            get(move || async move {
                Json(json!({"response": {"query_summary":
                    {"total_reviews": total, "total_positive": positive}}}))
            }),
        );
        let client = SteamClient {
            base_url: serve(app).await,
        };
        let work = client.reviews(&Client::new(), 1145360).await.unwrap();
        assert_eq!(work.ratings.first().map(|rating| rating.value), expected);
    }
}
