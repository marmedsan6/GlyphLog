//! Lo que se entiende de cada respuesta de Trakt, con el servidor falso.

use serde_json::json;

use super::*;
use crate::support_tests::FakeTrakt;

fn client(fake: &FakeTrakt) -> TraktClient {
    TraktClient::new(
        fake.url.clone(),
        "prueba".into(),
        ImageSigner::new("secreto"),
    )
}

#[tokio::test]
async fn search_mixes_series_and_movies_in_spanish_with_our_own_images() {
    let fake = FakeTrakt::start().await;
    let mut dune = FakeTrakt::item("1", "Dune", 2021, "released");
    dune["available_translations"] = json!(["en", "es"]);
    let mut foundation = FakeTrakt::item("1", "Foundation", 2021, "returning series");
    foundation["available_translations"] = json!(["es"]);
    foundation["images"]["poster"] = json!([]);
    fake.set(
        "/search/movie,show",
        json!([
            {"type": "movie", "movie": dune},
            {"type": "show", "show": foundation},
            {"type": "person", "person": {"name": "Nadie"}},
        ]),
    );
    fake.set(
        "/movies/1/translations/es",
        json!([
            {"title": "Duna", "country": "mx"}, {"title": "", "country": "es"}
        ]),
    );
    fake.set(
        "/shows/1/translations/es",
        json!([{"title": "Fundación", "country": "es"}]),
    );

    let found = client(&fake)
        .search(&Client::new(), "d", None)
        .await
        .unwrap();

    assert_eq!(found.len(), 2, "las personas no son obras");
    // La fila de España vacía dice que allí se titula igual que en origen.
    assert_eq!(
        (found[0].title.as_str(), found[0].entry_type),
        ("Dune", EntryType::Movie)
    );
    assert_eq!(found[0].release_status, Some(ReleaseStatus::Finished));
    let cover = found[0].cover_image.as_deref().unwrap();
    assert!(
        cover.starts_with("/api/v1/external/images/movies/1/") && cover.ends_with("/poster.webp"),
        "{cover}"
    );
    // Mismo número en Trakt, otra obra: la traducción no se confunde.
    assert_eq!(
        (found[1].title.as_str(), found[1].entry_type),
        ("Fundación", EntryType::Series)
    );
    assert_eq!(found[1].release_status, Some(ReleaseStatus::Ongoing));
    assert_eq!(found[1].cover_image, None);

    *fake.down.lock().unwrap() = true;
    assert!(
        client(&fake)
            .search(&Client::new(), "d", None)
            .await
            .is_none()
    );
}

#[tokio::test]
async fn a_series_counts_every_season_but_the_specials() {
    let fake = FakeTrakt::start().await;
    fake.show("7", "Serie", "returning series", &[(10, 10), (3, 8)]);
    let work = client(&fake)
        .work(&Client::new(), WorkKind::Series, "7")
        .await
        .unwrap();

    assert_eq!(work.total, Some(18));
    let now = Utc::now();
    let seasons: Vec<_> = work
        .seasons
        .iter()
        .map(|season| season.at(now))
        .map(|season| (season.number, season.episodes, season.aired))
        .collect();
    assert_eq!(seasons, [(1, 10, 10), (2, 8, 3)]);
    assert_eq!(work.synopsis.as_deref(), Some("In English."));
    assert!(!work.synopsis_in_spanish);
    assert_eq!(work.genres, ["Sci-Fi"]);
    assert_eq!(work.url.as_deref(), Some("https://trakt.tv/shows/obra-7"));
}

#[tokio::test]
async fn an_unknown_work_is_empty_and_an_outage_is_an_error() {
    let fake = FakeTrakt::start().await;
    let http = Client::new();
    let missing = client(&fake).work(&http, WorkKind::Movie, "9").await;
    assert_eq!(missing.unwrap(), Work::default());

    fake.set(
        "/shows/9",
        FakeTrakt::item("9", "Sin temporadas", 2020, "ended"),
    );
    // Trakt responde una lista vacía si no hay temporadas: que falten es un fallo.
    let broken = client(&fake).work(&http, WorkKind::Series, "9").await;
    assert!(broken.is_err());
    fake.set("/shows/9/seasons", json!([]));
    let bare = client(&fake).work(&http, WorkKind::Series, "9").await;
    assert_eq!(bare.unwrap().total, None);

    *fake.down.lock().unwrap() = true;
    let down = client(&fake).work(&http, WorkKind::Series, "9").await;
    assert!(down.is_err());
}

#[test]
fn seasons_without_dates_follow_the_aired_count() {
    let now = Utc::now();
    let at = |body: Value| {
        let seasons = parse_seasons(&body, now).unwrap();
        let season = seasons[0].at(now);
        (season.episodes, season.aired)
    };
    let undated = json!([{"number": 1, "episode_count": 4, "aired_episodes": 2, "episodes": [
        {"number": 1}, {"number": 2}, {"number": 3}, {"number": 4}]}]);
    assert_eq!(at(undated), (4, 2));
    // Anunciados de los que aún no hay ficha.
    let short = json!([{"number": 1, "episode_count": 6, "aired_episodes": 1, "episodes": [
        {"number": 1, "first_aired": "2020-01-01T00:00:00.000Z"}]}]);
    assert_eq!(at(short), (6, 1));
    let unlisted = json!([{"number": 1, "episode_count": 6, "aired_episodes": 6}]);
    assert_eq!(at(unlisted), (6, 6));
    let announced = json!([{"number": 1, "episode_count": 0, "aired_episodes": 0}]);
    assert_eq!(at(announced), (0, 0));
}

#[test]
fn an_episode_counts_as_aired_when_its_date_arrives() {
    let body = json!([{"number": 1, "episode_count": 2, "aired_episodes": 1, "episodes": [
        {"number": 1, "first_aired": "2026-12-01T00:00:00Z"},
        {"number": 2, "first_aired": "2026-12-08T00:00:00Z"}]}]);
    let day = |text: &str| text.parse::<DateTime<Utc>>().unwrap();
    let seasons = parse_seasons(&body, day("2026-12-02T00:00:00Z")).unwrap();
    assert_eq!(seasons[0].at(day("2026-12-07T23:59:00Z")).aired, 1);
    assert_eq!(seasons[0].at(day("2026-12-08T00:01:00Z")).aired, 2);
}

#[test]
fn seasons_that_make_no_sense_are_an_outage_and_not_an_empty_series() {
    let now = Utc::now();
    assert_eq!(
        parse_seasons(&json!([]), now).map(|seasons| seasons.len()),
        Some(0)
    );
    for broken in [
        Value::Null,
        json!({"error": "x"}),
        json!([{"number": 1, "episode_count": u64::MAX, "aired_episodes": 0}]),
    ] {
        assert!(parse_seasons(&broken, now).is_none(), "{broken}");
    }
}

#[tokio::test]
async fn a_work_is_found_by_the_id_of_another_catalog_and_only_if_it_is_the_same_kind() {
    let fake = FakeTrakt::start().await;
    let http = Client::new();
    let item = |id: &str, title: &str, imdb: &str, tmdb: u64| {
        let mut item = FakeTrakt::item(id, title, 2021, "released");
        item["ids"]["imdb"] = json!(imdb);
        item["ids"]["tmdb"] = json!(tmdb);
        item
    };
    fake.set(
        "/search/imdb/tt1",
        json!([
            {"type": "show", "show": item("1", "Otra cosa", "tt1", 5)},
            {"type": "movie", "movie": item("2", "Dune", "tt1", 5)},
        ]),
    );
    // TMDB numera aparte series y películas: el mismo número son dos obras.
    fake.set(
        "/search/tmdb/7",
        json!([
            {"type": "movie", "movie": item("3", "Película", "tt3", 7)},
            {"type": "show", "show": item("4", "Serie", "tt4", 7)},
        ]),
    );
    let ids = |imdb: Option<&str>, tmdb: Option<&str>| ScreenIds {
        imdb: imdb.map(Into::into),
        tmdb: tmdb.map(Into::into),
    };
    let client = client(&fake);
    let find = async |kind, ids: ScreenIds| {
        let found = client.find(&http, kind, &ids).await.ok()?;
        Some(found.and_then(|found| found.external_id))
    };

    let dune = ids(Some("tt1"), None);
    assert!(client.already_found(WorkKind::Movie, &dune).is_none());
    let found = find(WorkKind::Movie, dune.clone()).await;
    assert_eq!(found, Some(Some("2".into())));
    assert!(client.already_found(WorkKind::Movie, &dune).is_some());
    let by_tmdb = find(WorkKind::Series, ids(Some("tt9"), Some("7"))).await;
    assert_eq!(by_tmdb, Some(Some("4".into())));
    // Un número distinto del pedido no es la obra.
    fake.set(
        "/search/tmdb/8",
        json!([{"type": "show", "show": item("4", "Serie", "tt4", 7)}]),
    );
    let other = find(WorkKind::Series, ids(None, Some("8"))).await;
    assert_eq!(other, Some(None));

    *fake.down.lock().unwrap() = true;
    assert_eq!(find(WorkKind::Movie, ids(Some("tt2"), None)).await, None);
}
