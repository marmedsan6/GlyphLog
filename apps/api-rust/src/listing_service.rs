//! Los resultados públicos se comparten. La colección solo se cruza al servir la página.
use crate::{
    catalog_clients::{SearchResult, parse_igdb},
    collection_turn,
    discover_cache::{CachePolicy, DiscoverCache, LoadError, system_clock},
    entry_repository::{EntryType, ExternalSource, ReleaseStatus},
    error::ApiError,
    external_search::ExternalSearchService,
    season::{DateRange, Season, madrid_date},
    works_repository,
};
use chrono::{Datelike, Months, NaiveDate, Utc};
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListingQuery {
    #[serde(default = "catalog")]
    pub source: String,
    pub r#type: EntryType,
    pub year: i32,
    pub season: Option<Season>,
    pub month: Option<u32>,
    pub genre: Option<String>,
}
fn catalog() -> String {
    "catalog".into()
}

#[derive(Serialize, utoipa::ToSchema)]
pub(crate) struct ListingPage {
    pub items: Vec<ListingItem>,
    page: usize,
    pub has_more: bool,
}

#[derive(Clone, Serialize, utoipa::ToSchema)]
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
    #[schema(value_type=ExternalSource)]
    external_source: &'static str,
    external_id: String,
    #[schema(required)]
    season: Option<Season>,
    #[schema(required)]
    progress_total: Option<f64>,
    #[schema(required)]
    release_status: Option<ReleaseStatus>,
    #[schema(required)]
    pub entry_id: Option<Uuid>,
}
impl ListingItem {
    pub(crate) fn new(result: SearchResult, score: Option<f64>) -> Result<Self, LoadError> {
        Ok(Self {
            r#type: result.entry_type,
            title: result.title,
            year: result.year.and_then(|y| y.try_into().ok()),
            cover_url: result.cover_image,
            genres: result.genres,
            score: score.filter(|s| (0.0..=10.0).contains(s)),
            external_source: ExternalSource::for_type(result.entry_type).as_str(),
            external_id: result.external_id.ok_or(LoadError::Failed)?,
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
        let error = if self.source != "catalog" {
            "Fuente de catálogo desconocida."
        } else if !(1950..=max).contains(&self.year) {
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
        let from = NaiveDate::from_ymd_opt(self.year, month, 1).unwrap();
        DateRange {
            from,
            to: from + Months::new(count),
        }
    }
}

pub(crate) struct Listings {
    cache: DiscoverCache<Batch>,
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
                let mut same = owned.iter().filter(|e| e.r#type == item.r#type);
                // Igual que has_duplicate en el alta: un año desconocido admite cualquiera.
                item.entry_id = same
                    .clone()
                    .find(|e| {
                        e.external_source.as_deref() == Some(item.external_source)
                            && e.external_id.as_deref() == Some(&item.external_id)
                    })
                    .or_else(|| {
                        same.find(|e| {
                            e.external_id.is_none()
                                && e.title == item.title
                                && (e.year.is_none() || item.year.is_none() || e.year == item.year)
                        })
                    })
                    .map(|e| e.id);
            }
        }
        Ok(ListingPage {
            items,
            page,
            has_more: more && page < 50,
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
                item.year = Some(q.year);
                Ok(item)
            })
            .collect::<Result<_, LoadError>>()?;
        Ok(Batch::Ready(items, rows.len() > BATCH))
    }
}

impl ExternalSearchService {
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

#[cfg(test)]
#[path = "listing_tests.rs"]
mod tests;
