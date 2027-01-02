//! Capa personal de la portada: `/home/me` («Sigues viendo», «Tu ritmo», «En tu lista») y
//! `/home/for-you` («Para ti»).
//!
//! `/home/me` solo mira la caché de la temporada actual (`peek_current_season`) y nunca llama
//! a AniList; `/home/for-you` la recarga si hace falta, como el endpoint público.

use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveTime, Utc};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    collection_turn::{self, Turn},
    discover_cache::Unavailable,
    discover_clients::{AnimeItem, NextEpisode},
    discover_service::{DiscoverService, iso_utc},
    entry_repository::{EntryStatus, EntryType},
    error::ApiError,
    for_you::{self, Recommendations},
    home_repository::{self, LibraryEntry, PaceEvent, Shown},
    progress::ProgressUnit,
    season::madrid_date,
    title_match::{catalog_titles, normalize_title},
    work::{self, SeasonProgress},
};

const CONTINUING_LIMIT: usize = 8;
const PACE_WEEKS: usize = 8;
const FOR_YOU_UNAVAILABLE: &str =
    "No se pudieron cargar las recomendaciones de la temporada. Inténtalo más tarde.";

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = HomeMeResponse)]
pub(crate) struct HomeMe {
    continuing: Vec<ContinuingItem>,
    pace: Pace,
    library_titles: LibraryTitles,
    library_external_ids: LibraryExternalIds,
}

#[derive(utoipa::ToSchema, Debug, PartialEq, Serialize)]
pub(crate) struct ContinuingItem {
    entry_id: Uuid,
    title: String,
    #[serde(rename = "type")]
    kind: EntryType,
    #[schema(required)]
    cover_image: Option<String>,
    #[schema(required, value_type = Option<crate::season::Season>)]
    season: Option<String>,
    #[schema(required)]
    year: Option<i32>,
    #[schema(required)]
    current_progress: Option<f64>,
    #[schema(required)]
    progress_total: Option<f64>,
    #[schema(required)]
    progress_unit: Option<ProgressUnit>,
    #[schema(required)]
    available_episode: Option<i64>,
    #[schema(required)]
    next_episode: Option<NextEpisode>,
    /// Como en la entrada: `null` salvo en una serie con temporadas conocidas.
    #[schema(required)]
    seasons: Option<Vec<SeasonProgress>>,
}

#[derive(utoipa::ToSchema, Serialize)]
struct Pace {
    weeks: Vec<WeekPace>,
}

#[derive(utoipa::ToSchema, Debug, PartialEq, Serialize)]
pub(crate) struct WeekPace {
    week_start: NaiveDate,
    /// De anime y de series.
    episodes: f64,
    chapters: f64,
    hours: f64,
    /// Películas vistas.
    movies: f64,
}

/// Títulos de las entradas sin id externo, tal como están guardados, por tipo.
#[derive(utoipa::ToSchema, Debug, Default, PartialEq, Serialize)]
pub(crate) struct LibraryTitles {
    anime: Vec<String>,
    manga: Vec<String>,
    game: Vec<String>,
    series: Vec<String>,
    movie: Vec<String>,
}

/// Ids externos guardados, por origen y tipo.
#[derive(utoipa::ToSchema, Debug, Default, PartialEq, Serialize)]
pub(crate) struct LibraryExternalIds {
    anilist: AniListIds,
    igdb: IgdbIds,
    trakt: TraktIds,
}

#[derive(utoipa::ToSchema, Debug, Default, PartialEq, Serialize)]
struct AniListIds {
    anime: Vec<String>,
    manga: Vec<String>,
}

#[derive(utoipa::ToSchema, Debug, Default, PartialEq, Serialize)]
struct IgdbIds {
    game: Vec<String>,
}

#[derive(utoipa::ToSchema, Debug, Default, PartialEq, Serialize)]
struct TraktIds {
    series: Vec<String>,
    movie: Vec<String>,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct ForYouResponse {
    #[serde(flatten)]
    recommendations: Recommendations,
    #[schema(format = DateTime)]
    fetched_at: String,
    stale: bool,
}

/// `GET /home/me`: dos lecturas del usuario y la caché de temporada que ya haya. Devuelve
/// también el turno, que quien responde guarda hasta enviar la respuesta.
pub(crate) async fn me(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    discover: &DiscoverService,
) -> Result<(HomeMe, Turn), ApiError> {
    let now = Utc::now();
    let owner = owner(pool, jwt, token).await?;
    let turn = collection_turn::read().await?;
    let mut tx = pool.begin().await?;
    let library = home_repository::entries(&mut tx, owner, Shown::Home).await?;
    let events = home_repository::events_since(&mut tx, owner, pace_since(now)).await?;
    // Solo lecturas: se cierra sin confirmar, como las demás rutas de consulta.
    tx.rollback().await?;
    Ok((build_me(&library, &events, discover, now), turn))
}

/// `GET /home/for-you`. Ni la conexión ni el turno se retienen mientras se espera a AniList.
pub(crate) async fn for_you(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    discover: &DiscoverService,
) -> Result<(ForYouResponse, Turn), ApiError> {
    let owner = owner(pool, jwt, token).await?;
    let (mut library, mut turn) = for_you_library(pool, owner).await?;
    let stale = discover
        .peek_current_season()
        .is_none_or(|cached| cached.stale);
    if stale && for_you::has_enough_data(&library) {
        drop((library, turn));
        discover
            .current_season()
            .await
            .map_err(|Unavailable| ApiError::Unavailable(FOR_YOU_UNAVAILABLE))?;
        (library, turn) = for_you_library(pool, owner).await?;
    }
    let response = build_for_you(&library, discover, Utc::now()).await?;
    Ok((response, turn))
}

/// La sesión se comprueba antes de hacer cola.
async fn owner(pool: &PgPool, jwt: &JwtVerifier, token: &str) -> Result<Uuid, ApiError> {
    let mut tx = pool.begin().await?;
    let owner = auth::authenticate(&mut tx, jwt, token).await?.id;
    tx.rollback().await?;
    Ok(owner)
}

async fn for_you_library(
    pool: &PgPool,
    owner: Uuid,
) -> Result<(Vec<LibraryEntry>, Turn), ApiError> {
    let turn = collection_turn::read().await?;
    let mut db = pool.acquire().await?;
    let library = home_repository::entries(&mut db, owner, Shown::ForYou).await?;
    Ok((library, turn))
}

/// Respuesta de `/home/me` a partir de las filas del usuario y de la caché de temporada.
pub(crate) fn build_me(
    library: &[LibraryEntry],
    events: &[PaceEvent],
    discover: &DiscoverService,
    now: DateTime<Utc>,
) -> HomeMe {
    let season = discover.peek_current_season();
    let popular = season
        .as_ref()
        .map_or(&[][..], |cached| cached.data.popular.as_slice());
    HomeMe {
        continuing: continuing(library, popular),
        pace: Pace {
            weeks: weekly_pace(events, now),
        },
        library_titles: library_titles(library),
        library_external_ids: library_external_ids(library),
    }
}

/// Respuesta de `/home/for-you`. Sin datos suficientes responde `not_enough_data` sin pedir
/// la temporada, así que un fallo de AniList no lo convierte en 503 (EC-8). En ese caso
/// `fetched_at` y `stale` son los de la temporada en caché si la hay y, si no, `now` y
/// `false`, para que el contrato no cambie de tipos. Con datos suficientes recarga la
/// temporada actual si hace falta, como el endpoint público.
pub(crate) async fn build_for_you(
    library: &[LibraryEntry],
    discover: &DiscoverService,
    now: DateTime<Utc>,
) -> Result<ForYouResponse, ApiError> {
    if !for_you::has_enough_data(library) {
        let (fetched_at, stale) = discover
            .peek_current_season()
            .map_or((now, false), |cached| (cached.fetched_at, cached.stale));
        return Ok(ForYouResponse {
            recommendations: Recommendations::not_enough_data(),
            fetched_at: iso_utc(fetched_at),
            stale,
        });
    }
    let season = discover
        .current_season()
        .await
        .map_err(|Unavailable| ApiError::Unavailable(FOR_YOU_UNAVAILABLE))?;
    let lists = &season.data;
    Ok(ForYouResponse {
        recommendations: for_you::recommend(library, &lists.popular, &lists.top_rated),
        fetched_at: iso_utc(season.fetched_at),
        stale: season.stale,
    })
}

/// Lunes (Madrid) de la primera de las 8 semanas de «Tu ritmo».
fn first_week_start(now: DateTime<Utc>) -> NaiveDate {
    let today = madrid_date(now);
    let monday = today - Days::new(u64::from(today.weekday().num_days_from_monday()));
    monday - Days::new(7 * (PACE_WEEKS as u64 - 1))
}

/// Inicio de la consulta de eventos, con un día de margen sobre la frontera de Madrid; el
/// cálculo semanal descarta lo que quede fuera.
fn pace_since(now: DateTime<Utc>) -> DateTime<Utc> {
    (first_week_start(now) - Days::new(1))
        .and_time(NaiveTime::MIN)
        .and_utc()
}

/// Episodios, capítulos y horas marcados en cada una de las 8 semanas (lunes a domingo en
/// Madrid) que terminan en la actual. Solo cuentan los avances (`update` con delta positivo).
pub(crate) fn weekly_pace(events: &[PaceEvent], now: DateTime<Utc>) -> Vec<WeekPace> {
    let first = first_week_start(now);
    let mut totals = [[Decimal::ZERO; 4]; PACE_WEEKS];
    for event in events {
        let slot = match event.unit {
            ProgressUnit::Episodes => 0,
            ProgressUnit::Chapters => 1,
            ProgressUnit::Hours => 2,
            ProgressUnit::Views => 3,
            _ => continue,
        };
        let delta = event.current_value - event.previous_value.unwrap_or_default();
        if event.event_type != "update" || delta <= Decimal::ZERO {
            continue;
        }
        let days = (madrid_date(event.recorded_at) - first).num_days();
        if let Ok(week) = usize::try_from(days / 7)
            && days >= 0
            && week < PACE_WEEKS
        {
            totals[week][slot] += delta;
        }
    }
    totals
        .iter()
        .zip(0..)
        .map(|([episodes, chapters, hours, movies], index)| WeekPace {
            week_start: first + Days::new(7 * index),
            episodes: episodes.as_f64(),
            chapters: chapters.as_f64(),
            hours: hours.as_f64(),
            movies: movies.as_f64(),
        })
        .collect()
}

/// Entradas en curso: primero las que tienen un episodio emitido sin marcar, después por
/// última actividad (desc.) y título; como mucho 8.
pub(crate) fn continuing(library: &[LibraryEntry], popular: &[AnimeItem]) -> Vec<ContinuingItem> {
    let now = Utc::now();
    let mut rows: Vec<(&LibraryEntry, Option<&AnimeItem>, Option<i64>, String)> = library
        .iter()
        .filter(|entry| entry.status == EntryStatus::Watching)
        .map(|entry| {
            let airing = airing_match(entry, popular);
            let available = airing
                .and_then(|anime| available_episode(entry, anime))
                .or_else(|| available_in_series(entry, now));
            (entry, airing, available, normalize_title(&entry.title))
        })
        .collect();
    rows.sort_by(
        |(a, _, available_a, title_a), (b, _, available_b, title_b)| {
            available_b
                .is_some()
                .cmp(&available_a.is_some())
                .then_with(|| last_activity(b).cmp(&last_activity(a)))
                .then_with(|| title_a.cmp(title_b))
                .then_with(|| a.title.cmp(&b.title))
        },
    );
    rows.truncate(CONTINUING_LIMIT);
    rows.into_iter()
        .map(|(entry, airing, available_episode, _)| ContinuingItem {
            entry_id: entry.id,
            title: entry.title.clone(),
            kind: entry.kind,
            cover_image: entry.cover_image.clone(),
            season: entry.season.clone(),
            year: entry.year,
            current_progress: entry.current_progress.map(|value| value.as_f64()),
            progress_total: entry.progress_total.map(|value| value.as_f64()),
            progress_unit: entry.progress_unit,
            available_episode,
            next_episode: airing.and_then(|anime| anime.next_episode.clone()),
            seasons: entry
                .seasons
                .as_ref()
                .map(|seasons| seasons.iter().map(|season| season.at(now)).collect()),
        })
        .collect()
}

/// Serie de la temporada que corresponde a un anime: por id de AniList si la entrada lo
/// tiene y, si no, por título normalizado (inglés o romaji).
fn airing_match<'a>(entry: &LibraryEntry, popular: &'a [AnimeItem]) -> Option<&'a AnimeItem> {
    if entry.kind != EntryType::Anime {
        return None;
    }
    if let Some(id) = entry.catalog_id() {
        return popular.iter().find(|anime| anime.id.to_string() == id);
    }
    let title = normalize_title(&entry.title);
    popular.iter().find(|anime| {
        catalog_titles(
            anime.title_english.as_deref(),
            anime.title_romaji.as_deref(),
        )
        .contains(&title)
    })
}

/// Episodios ya emitidos: el anterior al próximo, o todos si la serie ha terminado.
fn aired_episodes(anime: &AnimeItem) -> Option<i64> {
    match (&anime.next_episode, anime.status.as_deref()) {
        (Some(next), _) => Some(next.number - 1),
        (None, Some("FINISHED")) => anime.episodes,
        _ => None,
    }
}

fn available_episode(entry: &LibraryEntry, anime: &AnimeItem) -> Option<i64> {
    let aired = Decimal::from(aired_episodes(anime)?);
    let progress = entry.current_progress.unwrap_or_default();
    if aired > progress {
        (progress.floor() + Decimal::ONE).to_i64()
    } else {
        None
    }
}

fn available_in_series(entry: &LibraryEntry, now: DateTime<Utc>) -> Option<i64> {
    let aired = Decimal::from(work::aired_episodes(entry.seasons.as_ref()?, now));
    let progress = entry.current_progress.unwrap_or_default();
    (aired > progress).then(|| (progress.floor() + Decimal::ONE).to_i64())?
}

fn last_activity(entry: &LibraryEntry) -> DateTime<Utc> {
    entry.last_event_at.unwrap_or(entry.updated_at)
}

pub(crate) fn library_titles(library: &[LibraryEntry]) -> LibraryTitles {
    let mut titles = LibraryTitles::default();
    for entry in library.iter().filter(|entry| entry.catalog_id().is_none()) {
        let group = match entry.kind {
            EntryType::Anime => &mut titles.anime,
            EntryType::Manga => &mut titles.manga,
            EntryType::Game => &mut titles.game,
            EntryType::Series => &mut titles.series,
            EntryType::Movie => &mut titles.movie,
        };
        group.push(entry.title.clone());
    }
    titles
}

pub(crate) fn library_external_ids(library: &[LibraryEntry]) -> LibraryExternalIds {
    let mut ids = LibraryExternalIds::default();
    for entry in library {
        if let Some(id) = entry.catalog_id() {
            let group = match entry.kind {
                EntryType::Anime => &mut ids.anilist.anime,
                EntryType::Manga => &mut ids.anilist.manga,
                EntryType::Game => &mut ids.igdb.game,
                EntryType::Series => &mut ids.trakt.series,
                EntryType::Movie => &mut ids.trakt.movie,
            };
            group.push(id.to_owned());
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::{Value, json};

    use super::*;
    use crate::{
        discover_cache::CachePolicy,
        discover_fixtures::{FakeOrigin, Reply, anime, anime_page},
        discover_service::{DiscoverConfig, SeasonPeriod},
    };

    const TODAY: &str = "2026-12-17T10:00:00Z";

    fn at(instant: &str) -> DateTime<Utc> {
        instant.parse().unwrap()
    }

    fn decimal(value: &str) -> Decimal {
        value.parse().unwrap()
    }

    fn event(
        kind: &str,
        unit: ProgressUnit,
        previous: Option<&str>,
        current: &str,
        recorded_at: &str,
    ) -> PaceEvent {
        PaceEvent {
            previous_value: previous.map(decimal),
            current_value: decimal(current),
            unit,
            event_type: kind.into(),
            recorded_at: at(recorded_at),
        }
    }

    fn week(start: &str, episodes: f64, chapters: f64, hours: f64) -> WeekPace {
        WeekPace {
            week_start: start.parse().unwrap(),
            episodes,
            chapters,
            hours,
            movies: 0.0,
        }
    }

    #[test]
    fn weekly_pace_covers_eight_madrid_weeks_and_counts_positive_updates() {
        use ProgressUnit::*;
        let events = [
            event("update", Episodes, Some("3"), "5", "2026-12-15T10:00:00Z"),
            // previous_value nulo cuenta como 0.
            event("update", Episodes, None, "4", "2026-12-08T10:00:00Z"),
            // Domingo 13 a las 23:30 en Madrid: semana del 7 de diciembre (EC-10).
            event("update", Episodes, Some("1"), "2", "2026-12-13T22:30:00Z"),
            // Lunes 14 a las 00:30 en Madrid: ya es la semana del 14.
            event("update", Episodes, Some("2"), "3", "2026-12-13T23:30:00Z"),
            event(
                "update",
                Chapters,
                Some("100"),
                "110",
                "2026-12-16T09:00:00Z",
            ),
            event("update", Hours, Some("1.5"), "4", "2026-12-16T09:00:00Z"),
            // Ignorados: reinicios, deltas negativos o nulos y otras unidades.
            event("reset", Episodes, None, "3", "2026-12-15T10:00:00Z"),
            event("reset", Episodes, Some("10"), "0", "2026-12-15T10:00:00Z"),
            event("update", Episodes, Some("8"), "6", "2026-12-15T10:00:00Z"),
            event("update", Episodes, Some("6"), "6", "2026-12-15T10:00:00Z"),
            event("update", Minutes, Some("0"), "90", "2026-12-15T10:00:00Z"),
            event("update", Volumes, Some("1"), "2", "2026-12-15T10:00:00Z"),
            event(
                "update",
                Percentage,
                Some("10"),
                "50",
                "2026-12-15T10:00:00Z",
            ),
            // Lunes 26 de octubre a las 00:00 en Madrid: primera semana.
            event("update", Episodes, Some("0"), "1", "2026-10-25T23:00:00Z"),
            // Domingo 25 de octubre a las 23:59 en Madrid y semana siguiente: fuera.
            event("update", Episodes, Some("0"), "7", "2026-10-25T22:59:00Z"),
            event("update", Episodes, Some("0"), "7", "2026-12-21T00:00:00Z"),
        ];
        let weeks = weekly_pace(&events, at(TODAY));
        assert_eq!(
            weeks,
            [
                week("2026-10-26", 1.0, 0.0, 0.0),
                week("2026-11-02", 0.0, 0.0, 0.0),
                week("2026-11-09", 0.0, 0.0, 0.0),
                week("2026-11-16", 0.0, 0.0, 0.0),
                week("2026-11-23", 0.0, 0.0, 0.0),
                week("2026-11-30", 0.0, 0.0, 0.0),
                week("2026-12-07", 5.0, 0.0, 0.0),
                week("2026-12-14", 3.0, 10.0, 2.5),
            ]
        );
        assert_eq!(
            serde_json::to_value(&weeks[7]).unwrap(),
            json!({"week_start": "2026-12-14", "episodes": 3.0, "chapters": 10.0, "hours": 2.5, "movies": 0.0})
        );
    }

    #[test]
    fn weekly_pace_without_events_is_eight_zero_weeks_ending_this_week() {
        // Domingo 2026-12-20 a las 23:30 en Madrid: sigue siendo la semana del 14.
        let weeks = weekly_pace(&[], at("2026-12-20T22:30:00Z"));
        assert_eq!(weeks.len(), 8);
        assert_eq!(weeks[0], week("2026-10-26", 0.0, 0.0, 0.0));
        assert_eq!(weeks[7], week("2026-12-14", 0.0, 0.0, 0.0));
    }

    fn airing(
        id: i64,
        english: &str,
        romaji: &str,
        status: &str,
        episodes: Option<i64>,
        next: Option<i64>,
    ) -> AnimeItem {
        AnimeItem {
            id,
            title: english.into(),
            title_english: Some(english.into()),
            title_romaji: Some(romaji.into()),
            cover_url: None,
            cover_color: None,
            score: Some(8.0),
            popularity: 1000,
            episodes,
            studio: None,
            genres: vec![],
            season: None,
            season_year: None,
            status: Some(status.into()),
            next_episode: next.map(|number| NextEpisode {
                number,
                airing_at: "2026-12-18T14:00:00Z".into(),
            }),
        }
    }

    fn popular() -> Vec<AnimeItem> {
        vec![
            airing(
                100,
                "The Apothecary Diaries Season 3",
                "Kusuriya no Hitorigoto 3",
                "RELEASING",
                Some(24),
                Some(12),
            ),
            airing(200, "Finished Show", "Owari", "FINISHED", Some(13), None),
            airing(300, "Not Yet", "Mada", "NOT_YET_RELEASED", None, None),
        ]
    }

    fn watching(
        title: &str,
        kind: EntryType,
        progress: Option<&str>,
        last_activity: &str,
    ) -> LibraryEntry {
        let mut entry = LibraryEntry::sample(title, kind);
        entry.status = EntryStatus::Watching;
        entry.current_progress = progress.map(decimal);
        entry.last_event_at = Some(at(last_activity));
        entry
    }

    fn titles(items: &[ContinuingItem]) -> Vec<&str> {
        items.iter().map(|item| item.title.as_str()).collect()
    }

    #[test]
    fn continuing_puts_new_episodes_first_and_matches_by_id_then_title() {
        let mut by_title = watching(
            "kusuriya no  HITORIGOTO 3",
            EntryType::Anime,
            Some("10"),
            "2026-01-01T00:00:00Z",
        );
        by_title.progress_total = Some(decimal("12"));
        by_title.season = Some("fall".into());
        by_title.year = Some(2026);
        let library = [
            by_title,
            // Id de AniList con un título que no coincide (CA-55).
            watching(
                "Título distinto",
                EntryType::Anime,
                Some("5.5"),
                "2026-02-01T00:00:00Z",
            )
            .with_external("anilist", "200"),
            // Con id, no se empareja por título aunque coincida.
            watching(
                "Finished Show",
                EntryType::Anime,
                Some("1"),
                "2026-12-10T00:00:00Z",
            )
            .with_external("anilist", "999"),
            // Al día: emitidos 11, progreso 11.
            watching(
                "The Apothecary Diaries Season 3",
                EntryType::Anime,
                Some("11"),
                "2026-12-09T00:00:00Z",
            ),
            // Mismo título, pero es manga: no se empareja.
            watching(
                "Kusuriya no Hitorigoto 3",
                EntryType::Manga,
                Some("2"),
                "2026-12-08T00:00:00Z",
            ),
            // Emitidos desconocidos.
            watching("Not Yet", EntryType::Anime, None, "2026-12-07T00:00:00Z"),
        ];
        let items = continuing(&library, &popular());
        assert_eq!(
            titles(&items),
            [
                "Título distinto",
                "kusuriya no  HITORIGOTO 3",
                "Finished Show",
                "The Apothecary Diaries Season 3",
                "Kusuriya no Hitorigoto 3",
                "Not Yet",
            ]
        );
        let available: Vec<Option<i64>> = items.iter().map(|item| item.available_episode).collect();
        assert_eq!(available, [Some(6), Some(11), None, None, None, None]);
        let next: Vec<Option<i64>> = items
            .iter()
            .map(|item| item.next_episode.as_ref().map(|next| next.number))
            .collect();
        assert_eq!(next, [None, Some(12), None, Some(12), None, None]);
        assert_eq!(
            serde_json::to_value(&items[1]).unwrap(),
            json!({
                "entry_id": library[0].id,
                "title": "kusuriya no  HITORIGOTO 3",
                "type": "anime",
                "cover_image": null,
                "season": "fall",
                "seasons": null,
                "year": 2026,
                "current_progress": 10.0,
                "progress_total": 12.0,
                "progress_unit": "episodes",
                "available_episode": 11,
                "next_episode": {"number": 12, "airing_at": "2026-12-18T14:00:00Z"}
            })
        );
    }

    #[test]
    fn continuing_only_watching_capped_at_eight_by_activity_then_title() {
        let mut library: Vec<LibraryEntry> = (1..=9)
            .map(|day| {
                watching(
                    &format!("Serie {day}"),
                    EntryType::Anime,
                    None,
                    &format!("2026-12-0{day}T00:00:00Z"),
                )
            })
            .collect();
        // Sin eventos: cuenta updated_at.
        let mut by_update = watching("Actualizada", EntryType::Game, None, "2026-01-01T00:00:00Z");
        by_update.last_event_at = None;
        by_update.updated_at = at("2026-12-05T00:00:00Z");
        library.push(by_update);
        // Empate de actividad: por título.
        library.push(watching(
            "Alfa",
            EntryType::Manga,
            None,
            "2026-12-05T00:00:00Z",
        ));
        let mut done = watching("Terminada", EntryType::Anime, None, "2026-12-31T00:00:00Z");
        done.status = EntryStatus::Completed;
        library.push(done);
        let items = continuing(&library, &[]);
        assert_eq!(
            titles(&items),
            [
                "Serie 9",
                "Serie 8",
                "Serie 7",
                "Serie 6",
                "Actualizada",
                "Alfa",
                "Serie 5",
                "Serie 4"
            ]
        );
        assert!(
            items
                .iter()
                .all(|item| item.available_episode.is_none() && item.next_episode.is_none())
        );
    }

    #[test]
    fn continuing_aired_episodes_rules() {
        let cases = [
            // (progreso, emitidos por next_episode − 1 = 11)
            ("The Apothecary Diaries Season 3", Some("10.5"), Some(11)),
            ("The Apothecary Diaries Season 3", Some("11"), None),
            ("The Apothecary Diaries Season 3", None, Some(1)),
            // FINISHED sin próximo episodio: emitidos = episodes (13).
            ("Owari", Some("12"), Some(13)),
            ("Owari", Some("13"), None),
            // Sin próximo episodio ni FINISHED: desconocido.
            ("Mada", Some("0"), None),
        ];
        for (title, progress, expected) in cases {
            let library = [watching(
                title,
                EntryType::Anime,
                progress,
                "2026-12-01T00:00:00Z",
            )];
            let items = continuing(&library, &popular());
            assert_eq!(items[0].available_episode, expected, "{title} {progress:?}");
        }
    }

    #[test]
    fn library_groups_titles_without_id_and_ids_by_source_and_type() {
        let library = [
            LibraryEntry::sample("Monster", EntryType::Anime),
            LibraryEntry::sample("Frieren", EntryType::Anime).with_external("anilist", "154587"),
            LibraryEntry::sample("Monster", EntryType::Manga),
            LibraryEntry::sample("Berserk", EntryType::Manga).with_external("anilist", "30002"),
            LibraryEntry::sample("Hades", EntryType::Game).with_external("igdb", "113112"),
            LibraryEntry::sample("Celeste", EntryType::Game),
            // Origen que no corresponde al tipo: cuenta como entrada sin id.
            LibraryEntry::sample("Raro", EntryType::Game).with_external("anilist", "1"),
            LibraryEntry::sample("Dark", EntryType::Series).with_external("trakt", "1"),
            LibraryEntry::sample("Her", EntryType::Movie).with_external("trakt", "1"),
            LibraryEntry::sample("Ran", EntryType::Movie),
        ];
        assert_eq!(
            serde_json::to_value(library_titles(&library)).unwrap(),
            json!({"anime": ["Monster"], "manga": ["Monster"], "game": ["Celeste", "Raro"],
                   "series": [], "movie": ["Ran"]})
        );
        assert_eq!(
            serde_json::to_value(library_external_ids(&library)).unwrap(),
            json!({
                "anilist": {"anime": ["154587"], "manga": ["30002"]},
                "igdb": {"game": ["113112"]},
                "trakt": {"series": ["1"], "movie": ["1"]}
            })
        );
    }

    async fn discover(reply: Reply) -> (DiscoverService, FakeOrigin) {
        let origin = FakeOrigin::start(reply).await;
        let config = DiscoverConfig {
            anilist_url: origin.url.clone(),
            igdb_base_url: origin.url.clone(),
            twitch_token_url: format!("{}/token", origin.url),
            igdb_client_id: "id".into(),
            igdb_client_secret: "secret".into(),
            policy: CachePolicy::default(),
        };
        let service = DiscoverService::new(config, Arc::new(|| at(TODAY)));
        (service, origin)
    }

    fn season_page() -> Value {
        // El fixture trae el episodio 12 como próximo: emitidos 11.
        let series = anime(154_587, "Frieren", 900, Some(90), &["Drama", "Fantasy"]);
        anime_page(1, vec![series], Some(vec![]))
    }

    #[tokio::test]
    async fn home_me_with_an_empty_season_cache_never_calls_anilist() {
        let (service, origin) = discover(Reply::Json(season_page())).await;
        let library = [watching(
            "Frieren",
            EntryType::Anime,
            Some("3"),
            "2026-12-01T00:00:00Z",
        )];
        let body = serde_json::to_value(build_me(&library, &[], &service, at(TODAY))).unwrap();
        assert_eq!(origin.count(), 0);
        assert_eq!(body["continuing"][0]["available_episode"], Value::Null);
        assert_eq!(body["continuing"][0]["next_episode"], Value::Null);
        assert_eq!(body["pace"]["weeks"].as_array().unwrap().len(), 8);
        assert_eq!(body["library_titles"]["anime"], json!(["Frieren"]));
        assert_eq!(body["library_external_ids"]["anilist"]["anime"], json!([]));

        // Con la temporada ya en caché (la cargó la portada pública) sí se empareja.
        service.anime_season(SeasonPeriod::Current).await.unwrap();
        let body = serde_json::to_value(build_me(&library, &[], &service, at(TODAY))).unwrap();
        assert_eq!(origin.count(), 1);
        assert_eq!(body["continuing"][0]["available_episode"], 4);
        assert_eq!(body["continuing"][0]["next_episode"]["number"], 12);
    }

    #[tokio::test]
    async fn empty_library_gives_empty_sections() {
        let (service, _origin) = discover(Reply::Json(season_page())).await;
        let body = serde_json::to_value(build_me(&[], &[], &service, at(TODAY))).unwrap();
        assert_eq!(body["continuing"], json!([]));
        assert_eq!(
            body["library_titles"],
            json!({"anime": [], "manga": [], "game": [], "series": [], "movie": []})
        );
        let weeks = body["pace"]["weeks"].as_array().unwrap();
        assert!(weeks.iter().all(|week| week["episodes"] == 0.0
            && week["chapters"] == 0.0
            && week["hours"] == 0.0));
    }

    fn liked_library() -> Vec<LibraryEntry> {
        ["Uno", "Dos", "Tres"]
            .into_iter()
            .map(|title| {
                let mut entry = LibraryEntry::sample(title, EntryType::Anime);
                entry.rating = Some(9.0);
                entry.genres = Some(sqlx::types::Json(vec!["Drama".into()]));
                entry
            })
            .collect()
    }

    #[tokio::test]
    async fn for_you_loads_the_season_and_recommends() {
        let (service, origin) = discover(Reply::Json(season_page())).await;
        let body = serde_json::to_value(
            build_for_you(&liked_library(), &service, at(TODAY))
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(origin.count(), 1);
        assert_eq!(body["status"], "ok");
        assert_eq!(body["favorite_genres"], json!(["Drama"]));
        assert_eq!(body["items"][0]["anime"]["id"], 154_587);
        assert_eq!(body["items"][0]["reason"]["kind"], "rated_entry");
        assert_eq!(body["fetched_at"], "2026-12-17T10:00:00Z");
        assert_eq!(body["stale"], false);

        let body =
            serde_json::to_value(build_for_you(&[], &service, at(TODAY)).await.unwrap()).unwrap();
        assert_eq!(
            (body["status"].clone(), body["items"].clone()),
            (json!("not_enough_data"), json!([]))
        );
        assert_eq!(origin.count(), 1);
    }

    #[tokio::test]
    async fn for_you_without_enough_data_is_200_even_if_anilist_fails() {
        let (service, origin) = discover(Reply::Status(500, None)).await;
        let mut two_liked = liked_library();
        two_liked.pop();
        let now = at("2026-12-17T11:00:00Z");
        for library in [Vec::new(), two_liked] {
            let response = build_for_you(&library, &service, now).await.unwrap();
            assert_eq!(
                serde_json::to_value(response).unwrap(),
                json!({
                    "status": "not_enough_data",
                    "favorite_genres": [],
                    "items": [],
                    // Sin temporada en caché: el momento de la respuesta y stale = false.
                    "fetched_at": "2026-12-17T11:00:00Z",
                    "stale": false
                })
            );
        }
        // Sin datos suficientes no hace falta la temporada: no se llama a AniList.
        assert_eq!(origin.count(), 0);
    }

    #[tokio::test]
    async fn for_you_without_enough_data_reports_the_cached_season_time() {
        let (service, origin) = discover(Reply::Json(season_page())).await;
        service.anime_season(SeasonPeriod::Current).await.unwrap();
        let response = build_for_you(&[], &service, at("2026-12-17T11:00:00Z"))
            .await
            .unwrap();
        let body = serde_json::to_value(response).unwrap();
        assert_eq!(body["status"], "not_enough_data");
        assert_eq!(body["fetched_at"], "2026-12-17T10:00:00Z");
        assert_eq!(body["stale"], false);
        assert_eq!(origin.count(), 1);
    }

    #[tokio::test]
    async fn for_you_is_503_when_anilist_fails_without_cache_but_home_me_still_answers() {
        let (service, origin) = discover(Reply::Status(500, None)).await;
        match build_for_you(&liked_library(), &service, at(TODAY)).await {
            Err(ApiError::Unavailable(detail)) => assert_eq!(detail, FOR_YOU_UNAVAILABLE),
            Err(other) => panic!("error inesperado: {other:?}"),
            Ok(_) => panic!("debía fallar sin datos de temporada"),
        }
        assert_eq!(
            FOR_YOU_UNAVAILABLE,
            "No se pudieron cargar las recomendaciones de la temporada. Inténtalo más tarde."
        );
        let calls = origin.count();
        let body =
            serde_json::to_value(build_me(&liked_library(), &[], &service, at(TODAY))).unwrap();
        assert_eq!(
            body["library_titles"]["anime"],
            json!(["Uno", "Dos", "Tres"])
        );
        assert_eq!(origin.count(), calls);
    }
}
