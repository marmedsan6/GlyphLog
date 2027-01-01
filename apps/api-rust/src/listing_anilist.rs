//! AniList comparte el límite entre manga y anime, incluso para periodos distintos.
use crate::{
    catalog_clients::{AniListClient, parse_anilist},
    discover_cache::LoadError,
    entry_repository::EntryType,
    listing_service::{BATCH, Batch, ListingItem, ListingQuery},
};
use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

impl AniListClient {
    pub(crate) async fn listing(
        &self,
        http: &Client,
        pause: &Mutex<Option<Instant>>,
        q: &ListingQuery,
        page: usize,
    ) -> Result<Batch, LoadError> {
        if self.limit_wait().is_some()
            || pause
                .lock()
                .unwrap()
                .is_some_and(|end| end > Instant::now())
        {
            return Err(LoadError::Failed);
        }
        let mut filters = if q.r#type == EntryType::Anime {
            "type: ANIME".to_owned()
        } else {
            "type: MANGA, format_in: [MANGA, ONE_SHOT]".to_owned()
        };
        if q.r#type == EntryType::Anime && q.month.is_none() {
            filters.push_str(&format!(
                ", seasonYear: {}",
                q.year.ok_or(LoadError::Failed)?
            ));
            if let Some(s) = q.season {
                filters.push_str(&format!(", season: {}", s.anilist()))
            }
        } else {
            let range = q.range();
            filters.push_str(&format!(
                ", startDate_greater: {}, startDate_lesser: {}",
                range.from.pred_opt().unwrap().format("%Y%m%d"),
                range.to.format("%Y%m%d")
            ));
        }
        if let Some(g) = q.genre_filter() {
            filters.push_str(&format!(", genre_in: [\"{g}\"]"))
        }
        let query = format!(
            "query {{ Page(page: {page}, perPage: {BATCH}) {{ pageInfo {{ hasNextPage }} media({filters}, isAdult: false, sort: POPULARITY_DESC) {{ id title {{ english romaji }} coverImage {{ large }} seasonYear season startDate {{ year }} genres episodes chapters status averageScore }} }} }}"
        );
        let response = http
            .post(&self.url)
            .json(&json!({"query":query}))
            .send()
            .await
            .map_err(|_| LoadError::Failed)?;
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            let wait = response
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok()?.parse().ok())
                .map(Duration::from_secs);
            let mut end = pause.lock().unwrap();
            let now = Instant::now();
            *end = (*end).max(
                now.checked_add(wait.unwrap_or(Duration::from_secs(60)))
                    .or(Some(now + Duration::from_secs(60))),
            );
            return Err(LoadError::RateLimited(wait));
        }
        let body: Value = response
            .error_for_status()
            .map_err(|_| LoadError::Failed)?
            .json()
            .await
            .map_err(|_| LoadError::Failed)?;
        let data = &body["data"]["Page"];
        let next = data["pageInfo"]["hasNextPage"]
            .as_bool()
            .ok_or(LoadError::Failed)?;
        let media = data["media"].as_array().ok_or(LoadError::Failed)?;
        let results = parse_anilist(&body, Some(q.r#type)).ok_or(LoadError::Failed)?;
        let items = results
            .into_iter()
            .zip(media)
            .map(|(r, v)| {
                let mut item = ListingItem::new(r, v["averageScore"].as_f64().map(|n| n / 10.))?;
                if item.year.is_none() {
                    item.year = v["startDate"]["year"]
                        .as_i64()
                        .and_then(|y| y.try_into().ok())
                }
                Ok(item)
            })
            .collect::<Result<_, LoadError>>()?;
        Ok(Batch::Ready(items, next))
    }
}
