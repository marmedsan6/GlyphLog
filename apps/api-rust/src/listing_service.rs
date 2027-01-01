//! Los resultados públicos se comparten. La colección solo se cruza al servir la página.
use crate::{
    catalog_clients::{SearchResult, parse_igdb},
    collection_turn,
    discover_cache::{CachePolicy, DiscoverCache, LoadError, system_clock},
    discover_service::{SeasonPeriod, iso_utc},
    entry_repository::{self, EntryStatus, EntryType, ExternalSource, ReleaseStatus},
    error::ApiError,
    external_search::ExternalSearchService,
    season::{DateRange, Season, first_of_month, madrid_date},
    works_repository,
};
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use uuid::Uuid;

const SIZE: usize = 12;
pub(crate) const BATCH: usize = 48;
const DOWN: ApiError =
    ApiError::Unavailable("No se ha podido consultar el catálogo. Vuelve a intentarlo más tarde.");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ListingSource {
    #[default]
    Catalog,
    Collection,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListingQuery {
    #[serde(default)]
    #[schema(required)]
    pub source: ListingSource,
    pub r#type: EntryType,
    pub year: Option<i32>,
    pub season: Option<Season>,
    pub month: Option<u32>,
    pub genre: Option<String>,
    pub status: Option<EntryStatus>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct ListingPage {
    pub items: Vec<ListingItem>,
    page: usize,
    pub has_more: bool,
    #[serde(skip)]
    pub total: Option<i64>,
}

#[derive(Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub(crate) struct ListingItem {
    r#type: EntryType,
    pub title: String,
    #[schema(required)]
    pub year: Option<i32>,
    #[schema(required)]
    cover_url: Option<String>,
    genres: Vec<String>,
    #[schema(required)]
    score: Option<f64>,
    #[schema(required)]
    rating: Option<f64>,
    #[schema(required,value_type=Option<ExternalSource>)]
    external_source: Option<String>,
    #[schema(required)]
    external_id: Option<String>,
    #[schema(required)]
    season: Option<Season>,
    #[schema(required)]
    progress_total: Option<f64>,
    #[schema(required)]
    release_status: Option<ReleaseStatus>,
    #[schema(required)]
    pub entry_id: Option<Uuid>,
}
impl From<entry_repository::Entry> for ListingItem {
    fn from(e: entry_repository::Entry) -> Self {
        use rust_decimal::prelude::ToPrimitive;
        Self {
            r#type: e.r#type,
            title: e.title,
            year: e.year,
            cover_url: e.cover_image,
            genres: e.genres.map(|g| g.0).unwrap_or_default(),
            score: None,
            rating: e.rating.and_then(|n| n.to_f64()),
            external_source: e.external_source,
            external_id: e.external_id,
            season: e.season.as_deref().and_then(Season::parse),
            progress_total: e.progress_total.and_then(|n| n.to_f64()),
            release_status: e.release_status,
            entry_id: Some(e.id),
        }
    }
}

/// Sin acentos ni signos: «Journey's» y «Journey’s» son el mismo título.
fn title_key(title: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let plain: String = title
        .nfd()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    crate::title_match::normalize_title(if plain.trim().is_empty() {
        title
    } else {
        &plain
    })
}

/// Las fuentes devuelven algo parecido aunque la obra no exista: sin una palabra en común, que
/// coincida el año no dice nada.
fn share_word(a: &str, b: &str) -> bool {
    let words = |text: &str| {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|word| word.chars().count() > 3)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let other = words(b);
    words(a).iter().any(|word| other.contains(word))
}

impl ListingItem {
    pub(crate) fn refresh(&mut self, owned: &[works_repository::OwnedWork]) {
        let mut same = owned.iter().filter(|e| e.r#type == self.r#type);
        self.entry_id = same
            .clone()
            .find(|e| {
                self.external_id.is_some()
                    && e.external_source == self.external_source
                    && e.external_id == self.external_id
            })
            .or_else(|| {
                let key = title_key(&self.title);
                same.find(|e| {
                    (self.external_id.is_none() || e.external_id.is_none())
                        && (e.year.is_none() || self.year.is_none() || e.year == self.year)
                        && title_key(&e.title) == key
                })
            })
            .map(|e| e.id);
    }

    pub(crate) fn new(result: SearchResult, score: Option<f64>) -> Result<Self, LoadError> {
        Ok(Self {
            r#type: result.entry_type,
            title: result.title,
            year: result.year.and_then(|y| y.try_into().ok()),
            cover_url: result.cover_image,
            genres: result.genres,
            score: score.filter(|s| (0.0..=10.0).contains(s)),
            rating: None,
            external_source: Some(ExternalSource::for_type(result.entry_type).as_str().into()),
            external_id: Some(result.external_id.ok_or(LoadError::Failed)?),
            season: result.season,
            progress_total: result.progress_total.and_then(|s| s.parse().ok()),
            release_status: result.release_status,
            entry_id: None,
        })
    }
}

// Slug, AniList, Trakt y filtro de IGDB. Solo se interpolan valores de esta tabla.
const GENRES: &[(&str, &str, &str, &str)] = &[
    ("action", "Action", "action", "themes = (1)"),
    ("adventure", "Adventure", "adventure", "genres = (31)"),
    ("comedy", "Comedy", "comedy", "themes = (27)"),
    ("drama", "Drama", "drama", "themes = (31)"),
    ("ecchi", "Ecchi", "", ""),
    ("fantasy", "Fantasy", "fantasy", "themes = (17)"),
    ("horror", "Horror", "horror", "themes = (19)"),
    ("mahou-shoujo", "Mahou Shoujo", "", ""),
    ("mecha", "Mecha", "", ""),
    ("music", "Music", "music", "genres = (7)"),
    ("mystery", "Mystery", "mystery", "themes = (43)"),
    ("psychological", "Psychological", "", ""),
    ("romance", "Romance", "romance", "themes = (44)"),
    ("sci-fi", "Sci-Fi", "science-fiction", "themes = (18)"),
    ("slice-of-life", "Slice of Life", "", ""),
    ("sports", "Sports", "", "genres = (14)"),
    ("supernatural", "Supernatural", "", ""),
    ("thriller", "Thriller", "thriller", "themes = (20)"),
    ("animation", "", "animation", ""),
    ("crime", "", "crime", ""),
    ("documentary", "", "documentary", ""),
    ("family", "", "family", ""),
    ("history", "", "history", "themes = (22)"),
    ("superhero", "", "superhero", ""),
    ("war", "", "war", "themes = (39)"),
    ("western", "", "western", ""),
    ("reality", "", "reality", ""),
    ("fighting", "", "", "genres = (4)"),
    ("shooter", "", "", "genres = (5)"),
    ("platform", "", "", "genres = (8)"),
    ("puzzle", "", "", "genres = (9)"),
    ("racing", "", "", "genres = (10)"),
    ("rpg", "", "", "genres = (12)"),
    ("simulator", "", "", "genres = (13)"),
    ("strategy", "", "", "genres = (15)"),
    ("indie", "", "", "genres = (32)"),
];

pub(crate) fn slugs() -> Vec<&'static str> {
    GENRES.iter().map(|g| g.0).collect()
}

impl ListingQuery {
    pub(crate) fn genre_filter(&self) -> Option<&'static str> {
        let slug = self.genre.as_deref()?;
        let row = GENRES.iter().find(|g| g.0 == slug)?;
        let value = match self.r#type {
            EntryType::Anime | EntryType::Manga => row.1,
            EntryType::Game => row.3,
            EntryType::Movie if slug == "reality" => return None,
            _ => row.2,
        };
        (!value.is_empty()).then_some(value)
    }

    fn validate(&self, page: usize) -> Result<(), ApiError> {
        let max = madrid_date(Utc::now()).year() + 2;
        let error = if page == 0 || page > i64::MAX as usize / SIZE {
            "Página no válida."
        } else if self.source == ListingSource::Collection {
            if self.month.is_some() || self.genre.is_some() {
                "La colección no admite filtros por mes ni género."
            } else if self.season.is_some()
                && (self.r#type != EntryType::Anime || self.year.is_none())
            {
                "La temporada de la colección requiere anime y año de estreno."
            } else {
                return Ok(());
            }
        } else if self.status.is_some() {
            "El estado solo se puede filtrar en la colección."
        } else if self.year.is_none() {
            "Indica el año del catálogo."
        } else if self.year.is_some_and(|year| !(1950..=max).contains(&year)) {
            return Err(ApiError::Invalid(format!(
                "El año debe estar entre 1950 y {max}."
            )));
        } else if self.month.is_some() && self.season.is_some() {
            "Elige un mes o una temporada, solo uno."
        } else if self.month.is_some_and(|m| !(1..=12).contains(&m)) {
            "El mes debe estar entre 1 y 12."
        } else if !(1..=50).contains(&page) {
            "La página debe estar entre 1 y 50."
        } else if self.genre.is_some() && self.genre_filter().is_none() {
            "Ese género no está disponible para este tipo de obra."
        } else {
            return Ok(());
        };
        Err(ApiError::Invalid(error.into()))
    }

    pub(crate) fn range(&self) -> DateRange {
        let (month, count) = match (self.month, self.season) {
            (Some(m), _) => (m, 1),
            (_, Some(Season::Winter)) => (1, 3),
            (_, Some(Season::Spring)) => (4, 3),
            (_, Some(Season::Summer)) => (7, 3),
            (_, Some(Season::Fall)) => (10, 3),
            _ => (1, 12),
        };
        let from =
            NaiveDate::from_ymd_opt(self.year.expect("catálogo validado"), month, 1).unwrap();
        DateRange {
            from,
            to: from + Months::new(count),
        }
    }
}

pub(crate) struct Listings {
    cache: DiscoverCache<Batch>,
    /// Estrenos de Inicio ya traducidos. Sin ella, cada visita volvería a pedir los títulos
    /// que Trakt no hubiera sabido dar.
    releases: DiscoverCache<Vec<ListingItem>>,
    pub(crate) pause: Mutex<Option<Instant>>,
    http: Client,
}

impl Default for Listings {
    fn default() -> Self {
        Self {
            cache: DiscoverCache::new(
                CachePolicy {
                    fresh_for: Duration::from_secs(86400),
                    stale_for: Duration::from_secs(7 * 86400),
                    ..Default::default()
                },
                system_clock(),
            ),
            releases: DiscoverCache::new(CachePolicy::default(), system_clock()),
            pause: Mutex::default(),
            http: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("cliente HTTP de listados"),
        }
    }
}

pub(crate) enum Batch {
    Ready(Vec<ListingItem>, bool),
    Screen(Vec<Value>, bool),
}

impl ExternalSearchService {
    pub(crate) async fn listing(
        &self,
        db: &PgPool,
        user: Uuid,
        q: &ListingQuery,
        page: usize,
    ) -> Result<ListingPage, ApiError> {
        q.validate(page)?;
        let skip = (page - 1) * SIZE;
        if q.source == ListingSource::Collection {
            let rows = entry_repository::listing(db, user, q, SIZE as i64, skip as i64).await?;
            let total = rows.first().map_or(0, |row| row.total);
            return Ok(ListingPage {
                has_more: total > (skip + rows.len()) as i64,
                items: rows
                    .into_iter()
                    .map(|row| ListingItem::from(row.entry))
                    .collect(),
                page,
                total: Some(total),
            });
        }
        let (mut items, more) = match q.r#type {
            EntryType::Series | EntryType::Movie => self.screen_page(q, skip).await?,
            _ => {
                let origin = skip / BATCH + 1;
                let batch = self
                    .listings
                    .cache
                    .get_or_load(&format!("{q:?}/{origin}"), || async {
                        if q.r#type == EntryType::Game {
                            self.games_batch(q, origin).await
                        } else {
                            self.anilist
                                .listing(&self.listings.http, &self.listings.pause, q, origin)
                                .await
                        }
                    })
                    .await
                    .map_err(|_| DOWN)?;
                let Batch::Ready(rows, next) = batch.data.as_ref() else {
                    return Err(ApiError::Internal);
                };
                let start = skip % BATCH;
                (
                    rows.iter().skip(start).take(SIZE).cloned().collect(),
                    rows.len() > start + SIZE || *next,
                )
            }
        };
        if !items.is_empty() {
            let _turn = collection_turn::read().await?;
            let owned = works_repository::owned_works(db, user).await?;
            for item in &mut items {
                item.refresh(&owned);
            }
        }
        Ok(ListingPage {
            items,
            page,
            has_more: more && page < 50,
            total: None,
        })
    }

    async fn games_batch(&self, q: &ListingQuery, page: usize) -> Result<Batch, LoadError> {
        if !self.igdb.has_credentials() {
            return Err(LoadError::Failed);
        }
        let range = q.range();
        let (from, to) = range.timestamps();
        let sort = if range.from > madrid_date(Utc::now()) {
            "hypes"
        } else {
            "total_rating_count"
        };
        let filter = q
            .genre_filter()
            .map(|g| format!(" & {g}"))
            .unwrap_or_default();
        let body = format!(
            "fields name, first_release_date, genres.name, cover.image_id, total_rating; where first_release_date >= {from} & first_release_date < {to} & version_parent = null & game_type = (0,8,9,10) & (hypes > 0 | total_rating_count > 0){filter}; sort {sort} desc; limit {}; offset {};",
            BATCH + 1,
            (page - 1) * BATCH
        );
        let rows = self
            .igdb
            .query(&self.listings.http, &self.igdb.games_url, body)
            .await
            .ok_or(LoadError::Failed)?;
        let items = rows
            .iter()
            .take(BATCH)
            .map(|v| {
                let mut item = ListingItem::new(
                    parse_igdb(v).ok_or(LoadError::Failed)?,
                    v["total_rating"].as_f64().map(|n| n / 10.),
                )?;
                item.year = q.year;
                Ok(item)
            })
            .collect::<Result<_, LoadError>>()?;
        Ok(Batch::Ready(items, rows.len() > BATCH))
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct ReleasesResponse {
    items: Vec<ListingItem>,
    #[schema(format = DateTime)]
    fetched_at: String,
    stale: bool,
}

/// Lo que admite `type` en los estrenos: el anime tiene su temporada y los juegos, su lista.
pub(crate) fn screen_type(raw: Option<&str>) -> Result<EntryType, ApiError> {
    match raw.and_then(EntryType::parse) {
        Some(kind @ (EntryType::Series | EntryType::Movie)) => Ok(kind),
        _ => Err(ApiError::Invalid(
            "Input should be 'series' or 'movie'".into(),
        )),
    }
}

impl ExternalSearchService {
    /// Series y películas que se estrenan este mes o el que viene, para Inicio. Son las del
    /// chat, sin cruzar con ninguna colección: la respuesta es la misma para todo el mundo.
    pub(crate) async fn releases(
        &self,
        kind: EntryType,
        period: SeasonPeriod,
        now: DateTime<Utc>,
    ) -> Result<ReleasesResponse, ApiError> {
        let month = first_of_month(madrid_date(now))
            + Months::new(match period {
                SeasonPeriod::Current => 0,
                SeasonPeriod::Next => 1,
            });
        let query = ListingQuery {
            source: ListingSource::Catalog,
            r#type: kind,
            year: Some(month.year()),
            season: None,
            month: Some(month.month()),
            genre: None,
            status: None,
        };
        let cached = self
            .listings
            .releases
            .get_or_load(&format!("{}:{month}", kind.as_str()), || async {
                let (items, _) = self
                    .screen_page(&query, 0)
                    .await
                    .map_err(|_| LoadError::Failed)?;
                Ok(items)
            })
            .await
            .map_err(|_| DOWN)?;
        Ok(ReleasesResponse {
            items: cached.data.as_ref().clone(),
            fetched_at: iso_utc(cached.fetched_at),
            stale: cached.stale,
        })
    }

    async fn screen_page(
        &self,
        q: &ListingQuery,
        skip: usize,
    ) -> Result<(Vec<ListingItem>, bool), ApiError> {
        let calendar = q.season.is_some() || q.month.is_some();
        let range = q.range();
        let mut start = range.from;
        let mut page = 1;
        let mut rows = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let http = &self.listings.http;
        loop {
            let mut query = q.clone();
            if calendar {
                query.season = None;
                query.month = Some(start.month());
            }
            let batch = self
                .listings
                .cache
                .get_or_load(&format!("{query:?}/{page}"), || {
                    self.trakt.listing(http, &query, page)
                })
                .await
                .map_err(|_| DOWN)?;
            let Batch::Screen(items, next) = batch.data.as_ref() else {
                return Err(ApiError::Internal);
            };
            for item in items {
                let id = crate::trakt_client::id(item).ok_or(DOWN)?;
                if seen.insert(id) {
                    rows.push((id, item.clone()))
                }
            }
            if calendar {
                start = start + Months::new(1);
                if start >= range.to {
                    break;
                }
            } else {
                // Tras retirar anime y donghua puede hacer falta parte del bloque siguiente.
                if !next || rows.len() > skip + SIZE {
                    break;
                }
                if page >= 50 {
                    return Err(DOWN);
                }
                page += 1;
            }
        }
        if calendar {
            rows.sort_by_key(|(_, v)| std::cmp::Reverse(v["votes"].as_u64().unwrap_or(0)))
        }
        let more = rows.len() > skip + SIZE;
        let items = futures_util::future::try_join_all(rows.into_iter().skip(skip).take(SIZE).map(
            |(id, v)| async move {
                let result = self.trakt.result(http, q.r#type.into(), id, &v).await;
                ListingItem::new(result, v["rating"].as_f64()).map_err(|_| DOWN)
            },
        ))
        .await?;
        Ok((items, more))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    title: String,
    r#type: EntryType,
    year: i32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindInput {
    candidates: Vec<Candidate>,
}

pub(crate) async fn find_work(
    catalog: &ExternalSearchService,
    db: &PgPool,
    user: Uuid,
    input: &Value,
) -> Result<(String, Vec<ListingItem>), ApiError> {
    let invalid = || {
        (
            "Indica de una a tres obras con título, tipo y año.".to_owned(),
            vec![],
        )
    };
    let Ok(FindInput { candidates }) = serde_json::from_value(input.clone()) else {
        return Ok(invalid());
    };
    if !(1..=3).contains(&candidates.len())
        || candidates
            .iter()
            .any(|c| c.title.trim().is_empty() || c.title.chars().count() > 300)
    {
        return Ok(invalid());
    }
    let owned = {
        let _turn = collection_turn::read().await?;
        works_repository::owned_works(db, user).await?
    };
    let mut items: Vec<ListingItem> = Vec::new();
    let mut failed = false;
    for candidate in candidates {
        let key = title_key(&candidate.title);
        let kind = candidate.r#type;
        let local = owned
            .iter()
            .filter(|e| e.r#type == kind && title_key(&e.title) == key)
            .min_by_key(|e| e.year != Some(candidate.year));
        let item = if let Some(entry) = local {
            let Some(entry) =
                entry_repository::find_owned(&mut *db.acquire().await?, entry.id, user).await?
            else {
                continue;
            };
            ListingItem::from(entry)
        } else {
            let response = catalog.search(candidate.title.trim(), Some(kind)).await;
            failed |= response.failed;
            let Some(mut item) = response
                .results
                .into_iter()
                .filter(|r| r.entry_type == kind)
                .filter_map(|r| {
                    let names = [
                        Some(title_key(&r.title)),
                        r.original_title.as_deref().map(title_key),
                    ];
                    let exact = names.iter().flatten().any(|name| *name == key);
                    let similar = names.iter().flatten().any(|name| share_word(name, &key));
                    let item = ListingItem::new(r, None).ok()?;
                    // Con el año justo antes que con uno de margen: las secuelas y los cortos
                    // de la misma obra suelen salir el año de al lado.
                    let gap = item.year.map_or(2, |y| y.abs_diff(candidate.year));
                    (exact || (similar && gap <= 1)).then_some(((!exact, gap), item))
                })
                .min_by_key(|(rank, _)| *rank)
                .map(|(_, item)| item)
            else {
                continue;
            };
            item.refresh(&owned);
            item
        };
        if !items.iter().any(|other| {
            (item.entry_id.is_some() && item.entry_id == other.entry_id)
                || (item.r#type == other.r#type
                    && item.external_id.is_some()
                    && item.external_id == other.external_id
                    && item.external_source == other.external_source)
        }) {
            items.push(item);
        }
    }
    let mut text = if items.is_empty() {
        if failed {
            String::new()
        } else {
            "No se han encontrado coincidencias. Pide otro detalle.".into()
        }
    } else {
        let confirmed:Vec<_>=items.iter().map(|i|serde_json::json!({"título":i.title,"tipo":i.r#type,"año":i.year,"en_colección":i.entry_id.is_some()})).collect();
        format!(
            "Obras confirmadas en las tarjetas: {}",
            Value::Array(confirmed)
        )
    };
    if failed {
        text.push_str(" El catálogo no responde. No se han podido comprobar todos los candidatos.");
    }
    Ok((text, items))
}

#[cfg(test)]
#[path = "listing_tests.rs"]
mod tests;
