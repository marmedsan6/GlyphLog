//! Métricas que comparte el dashboard con la API de FastAPI.

use std::collections::BTreeMap;

use chrono::{Days, Local, NaiveDate, TimeDelta, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use sqlx::PgPool;

use crate::{
    auth::{self, JwtVerifier},
    error::ApiError,
    stats_repository,
};

const TYPES: [&str; 5] = ["anime", "manga", "game", "series", "movie"];
const STATUSES: [&str; 5] = [
    "watching",
    "completed",
    "on_hold",
    "dropped",
    "plan_to_watch",
];

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = UserStats)]
pub(crate) struct Overview {
    total_entries: usize,
    by_type: BTreeMap<&'static str, usize>,
    by_status: BTreeMap<&'static str, usize>,
    #[schema(minimum = 0, maximum = 10)]
    avg_rating: f64,
    avg_rating_by_type: BTreeMap<&'static str, f64>,
    #[schema(minimum = 0, maximum = 100)]
    completion_rate: f64,
    completion_rate_by_type: BTreeMap<&'static str, f64>,
    top_genres: Vec<(String, usize)>,
    #[schema(value_type = BTreeMap<String, usize>)]
    rating_distribution: BTreeMap<i64, usize>,
    total_progress: BTreeMap<String, f64>,
    entries_by_month: Vec<(String, i64)>,
    current_streak_days: usize,
}

#[derive(Default)]
struct Metrics {
    total: usize,
    completed: usize,
    rated: usize,
    rating_sum: f64,
}

impl Metrics {
    fn add(&mut self, completed: bool, rating: Option<f64>) {
        self.total += 1;
        self.completed += usize::from(completed);
        if let Some(rating) = rating {
            self.rated += 1;
            self.rating_sum += rating;
        }
    }

    fn average(&self) -> f64 {
        divide(self.rating_sum, self.rated)
    }

    fn completion(&self) -> f64 {
        divide(self.completed as f64, self.total) * 100.0
    }
}

fn divide(numerator: f64, denominator: usize) -> f64 {
    if denominator == 0 {
        0.0
    } else {
        numerator / denominator as f64
    }
}

pub(crate) async fn overview(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<Overview, ApiError> {
    // FastAPI toca el token activo en esta transacción, pero cierra sin confirmarla.
    let mut tx = pool.begin().await?;
    let owner = auth::authenticate(&mut tx, jwt, token).await?.id;
    let entries = stats_repository::entries(&mut tx, owner).await?;
    let mut total = Metrics::default();
    let mut per_type = BTreeMap::from(TYPES.map(|kind| (kind, Metrics::default())));
    let mut by_status = BTreeMap::from(STATUSES.map(|status| (status, 0)));
    let mut rating_distribution = BTreeMap::new();
    let mut progress = BTreeMap::<String, Decimal>::new();
    let (entries_by_month, current_streak_days) = if entries.is_empty() {
        (Vec::new(), 0)
    } else {
        rating_distribution.extend((1..=10).map(|rating| (rating, 0)));
        let now = Local::now();
        let local_cutoff = now.naive_local() - TimeDelta::days(365);
        // asyncpg interpreta el datetime naïve como hora local al codificar timestamptz.
        let cutoff = local_cutoff
            .and_local_timezone(Local)
            .earliest()
            .map_or_else(
                || {
                    local_cutoff
                        .and_local_timezone(*now.offset())
                        .unwrap()
                        .with_timezone(&Utc)
                },
                |time| time.with_timezone(&Utc),
            );
        let months = stats_repository::months(&mut tx, owner, cutoff).await?;
        let days = stats_repository::event_dates(&mut tx, owner).await?;
        (months, streak(&days, Local::now().date_naive()))
    };
    for entry in entries {
        let status = by_status
            .get_mut(entry.status.as_str())
            .ok_or(ApiError::Internal)?;
        *status += 1;
        let completed = entry.status == "completed";
        let rating = entry.rating;
        total.add(completed, rating);
        per_type
            .get_mut(entry.kind.as_str())
            .ok_or(ApiError::Internal)?
            .add(completed, rating);
        // Python round() resuelve los empates hacia el entero par, incluso para datos legados.
        if let Some(rating) = rating
            && let Some(count) = rating_distribution.get_mut(&(rating.round_ties_even() as i64))
        {
            *count += 1;
        }
        if let (Some(unit), Some(value)) = (entry.unit, entry.progress) {
            *progress.entry(unit).or_default() += value;
        }
    }
    tx.rollback().await?;
    let avg_rating = total.average();
    if !(0.0..=10.0).contains(&avg_rating) {
        // FastAPI valida el promedio global al construir UserStats.
        return Err(ApiError::Internal);
    }
    Ok(Overview {
        total_entries: total.total,
        by_type: per_type
            .iter()
            .map(|(&kind, stats)| (kind, stats.total))
            .collect(),
        by_status,
        avg_rating,
        avg_rating_by_type: per_type
            .iter()
            .map(|(&kind, stats)| (kind, stats.average()))
            .collect(),
        completion_rate: total.completion(),
        completion_rate_by_type: per_type
            .iter()
            .map(|(&kind, stats)| (kind, stats.completion()))
            .collect(),
        top_genres: Vec::new(),
        rating_distribution,
        total_progress: progress
            .into_iter()
            .map(|(unit, total)| (unit, total.as_f64()))
            .collect(),
        entries_by_month,
        current_streak_days,
    })
}

fn streak(days: &[NaiveDate], today: NaiveDate) -> usize {
    days.iter()
        .enumerate()
        .take_while(|&(index, day)| today.checked_sub_days(Days::new(index as u64)) == Some(*day))
        .count()
}
