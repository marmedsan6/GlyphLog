//! Lecturas de la capa personal de la portada (`/home/me`, `/home/for-you`).
//!
//! Las dos consultas filtran por el propietario; los cálculos se hacen en `home_service` y
//! `for_you`, que se prueban sin base de datos.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::{PgConnection, types::Json};
use uuid::Uuid;

use crate::{
    entry_repository::{EntryStatus, EntryType, ExternalSource},
    progress::ProgressUnit,
    work::WorkSeason,
};

/// Entrada de la biblioteca con lo que usan «Sigues viendo», «En tu lista» y «Para ti».
#[derive(sqlx::FromRow)]
pub(crate) struct LibraryEntry {
    pub(crate) id: Uuid,
    pub(crate) title: String,
    pub(crate) kind: EntryType,
    pub(crate) status: EntryStatus,
    pub(crate) rating: Option<f64>,
    pub(crate) genres: Option<Json<Vec<String>>>,
    pub(crate) cover_image: Option<String>,
    pub(crate) season: Option<String>,
    pub(crate) year: Option<i32>,
    pub(crate) current_progress: Option<Decimal>,
    pub(crate) progress_total: Option<Decimal>,
    pub(crate) progress_unit: Option<ProgressUnit>,
    pub(crate) external_source: Option<String>,
    pub(crate) external_id: Option<String>,
    pub(crate) created_at: DateTime<Utc>,
    pub(crate) updated_at: DateTime<Utc>,
    /// Último `recorded_at` de sus eventos de progreso.
    pub(crate) last_event_at: Option<DateTime<Utc>>,
    pub(crate) seasons: Option<Json<Vec<WorkSeason>>>,
}

impl LibraryEntry {
    /// Id externo si su origen corresponde al tipo (AniList para anime y manga, IGDB para
    /// juegos, Trakt para series y películas). Una entrada sin él se empareja por título.
    pub(crate) fn catalog_id(&self) -> Option<&str> {
        let id = self.external_id.as_deref()?;
        let source = ExternalSource::parse(self.external_source.as_deref()?)?;
        (source == ExternalSource::for_type(self.kind)).then_some(id)
    }
}

/// Evento de progreso para «Tu ritmo».
#[derive(sqlx::FromRow)]
pub(crate) struct PaceEvent {
    pub(crate) previous_value: Option<Decimal>,
    pub(crate) current_value: Decimal,
    pub(crate) unit: ProgressUnit,
    pub(crate) event_type: String,
    pub(crate) recorded_at: DateTime<Utc>,
}

// `genres` es JSON y SQLAlchemy guarda el literal `null` cuando no hay géneros: NULLIF lo
// convierte en NULL de SQL para que se lea como `None`, como en `entry_repository`.
const ENTRIES: &str = "
    SELECT e.id, e.title, e.type AS kind, e.status, e.rating::float8 AS rating,
        NULLIF(CASE WHEN $2 THEN e.genres::jsonb END, 'null'::jsonb) AS genres,
        CASE WHEN NOT $2 THEN e.cover_image END AS cover_image, e.season, e.year, e.current_progress,
        e.progress_total, e.progress_unit, e.external_source, e.external_id, e.created_at,
        e.updated_at,
        (SELECT max(p.recorded_at) FROM progress_events p WHERE p.entry_id = e.id)
            AS last_event_at,
        (SELECT NULLIF(w.data->'seasons', '[]'::jsonb) FROM works w
         WHERE e.type = 'series' AND e.external_source = 'trakt'
         AND w.source = 'trakt_show' AND w.external_id = e.external_id) AS seasons
    FROM entries e WHERE e.user_id = $1 ORDER BY e.title";

/// «Para ti» usa los géneros y la portada personal, las portadas. Son lo que más ocupa: cada
/// ruta pide solo lo suyo.
#[derive(Clone, Copy)]
pub(crate) enum Shown {
    Home,
    ForYou,
}

pub(crate) async fn entries(
    db: &mut PgConnection,
    owner: Uuid,
    shown: Shown,
) -> Result<Vec<LibraryEntry>, sqlx::Error> {
    sqlx::query_as(ENTRIES)
        .bind(owner)
        .bind(matches!(shown, Shown::ForYou))
        .fetch_all(db)
        .await
}

/// Avances del propietario desde `since`, sumados por día de Madrid y unidad. El historial de
/// una entrada no tiene tope: evento a evento no cabría en memoria.
pub(crate) async fn events_since(
    db: &mut PgConnection,
    owner: Uuid,
    since: DateTime<Utc>,
) -> Result<Vec<PaceEvent>, sqlx::Error> {
    sqlx::query_as(
        "SELECT NULL::numeric AS previous_value,
                sum(p.current_value - COALESCE(p.previous_value, 0)) AS current_value,
                p.unit, 'update' AS event_type, min(p.recorded_at) AS recorded_at
         FROM progress_events p JOIN entries e ON e.id = p.entry_id
         WHERE e.user_id = $1 AND p.recorded_at >= $2 AND p.event_type = 'update'
           AND p.current_value > COALESCE(p.previous_value, 0)
         GROUP BY (p.recorded_at AT TIME ZONE 'Europe/Madrid')::date, p.unit",
    )
    .bind(owner)
    .bind(since)
    .fetch_all(db)
    .await
}

#[cfg(test)]
impl LibraryEntry {
    /// Entrada pendiente, sin nota, géneros, progreso ni id externo.
    pub(crate) fn sample(title: &str, kind: EntryType) -> Self {
        let created_at = "2026-01-01T00:00:00Z".parse().unwrap();
        Self {
            id: Uuid::new_v4(),
            title: title.into(),
            kind,
            status: EntryStatus::PlanToWatch,
            rating: None,
            genres: None,
            cover_image: None,
            season: None,
            year: None,
            current_progress: None,
            progress_total: None,
            progress_unit: Some(kind.fixed_unit()),
            external_source: None,
            external_id: None,
            created_at,
            updated_at: created_at,
            last_event_at: None,
            seasons: None,
        }
    }

    pub(crate) fn with_external(mut self, source: &str, id: &str) -> Self {
        self.external_source = Some(source.into());
        self.external_id = Some(id.into());
        self
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn entries_query_reads_json_null_genres_as_sql_null() {
        assert!(super::ENTRIES.contains("'null'::jsonb) AS genres"));
        assert!(super::ENTRIES.contains("WHERE e.user_id = $1"));
    }
}
