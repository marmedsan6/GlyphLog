//! Temporadas de anime y periodos de juegos con las fronteras de `Europe/Madrid`.

use chrono::{DateTime, Datelike, Months, NaiveDate, TimeZone, Utc};
use chrono_tz::Europe::Madrid;
use serde::Serialize;

use crate::error::ApiError;

/// Temporada de emisión de AniList.
#[derive(
    utoipa::ToSchema, Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
#[schema(as = AnimeSeason)]
pub(crate) enum Season {
    Winter,
    Spring,
    Summer,
    Fall,
}

impl Season {
    /// Valor guardado en `entries.season` y aceptado por la API (`fall`).
    pub(crate) fn parse(text: &str) -> Option<Self> {
        [Self::Winter, Self::Spring, Self::Summer, Self::Fall]
            .into_iter()
            .find(|season| season.as_str() == text)
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Winter => "winter",
            Self::Spring => "spring",
            Self::Summer => "summer",
            Self::Fall => "fall",
        }
    }

    /// Valor del enum `MediaSeason` de AniList.
    pub(crate) fn anilist(self) -> &'static str {
        match self {
            Self::Winter => "WINTER",
            Self::Spring => "SPRING",
            Self::Summer => "SUMMER",
            Self::Fall => "FALL",
        }
    }

    pub(crate) fn from_anilist(raw: &str) -> Option<Self> {
        [Self::Winter, Self::Spring, Self::Summer, Self::Fall]
            .into_iter()
            .find(|season| season.anilist() == raw)
    }

    fn of_month(month: u32) -> Self {
        match month {
            1..=3 => Self::Winter,
            4..=6 => Self::Spring,
            7..=9 => Self::Summer,
            _ => Self::Fall,
        }
    }
}

/// Temporada con su año (`seasonYear` en AniList).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AnimeSeason {
    pub(crate) season: Season,
    pub(crate) year: i32,
}

impl AnimeSeason {
    pub(crate) fn current(now: DateTime<Utc>) -> Self {
        let today = madrid_date(now);
        Self {
            season: Season::of_month(today.month()),
            year: today.year(),
        }
    }

    pub(crate) fn next(self) -> Self {
        let (season, year) = match self.season {
            Season::Winter => (Season::Spring, self.year),
            Season::Spring => (Season::Summer, self.year),
            Season::Summer => (Season::Fall, self.year),
            Season::Fall => (Season::Winter, self.year + 1),
        };
        Self { season, year }
    }
}

/// Periodo de lanzamientos de «Los juegos más esperados».
#[derive(utoipa::ToSchema, Clone, Copy, Debug, PartialEq, Eq)]
#[schema(rename_all = "lowercase")]
pub(crate) enum GameWindow {
    Month,
    Quarter,
}

impl GameWindow {
    pub(crate) fn parse(raw: Option<&str>) -> Result<Self, ApiError> {
        match raw {
            None | Some("month") => Ok(Self::Month),
            Some("quarter") => Ok(Self::Quarter),
            Some(_) => Err(ApiError::Invalid(
                "Input should be 'month' or 'quarter'".into(),
            )),
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Month => "month",
            Self::Quarter => "quarter",
        }
    }
}

/// Intervalo de fechas de Madrid; `to` no se incluye.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DateRange {
    pub(crate) from: NaiveDate,
    pub(crate) to: NaiveDate,
}

impl DateRange {
    pub(crate) fn for_window(window: GameWindow, now: DateTime<Utc>) -> Self {
        let month_start = first_of_month(madrid_date(now));
        let next_month = month_start + Months::new(1);
        match window {
            GameWindow::Month => Self {
                from: month_start,
                to: next_month,
            },
            GameWindow::Quarter => Self {
                from: next_month,
                to: next_month + Months::new(3),
            },
        }
    }

    /// Instantes Unix de las 00:00 de Madrid de cada frontera.
    pub(crate) fn timestamps(self) -> (i64, i64) {
        (madrid_midnight(self.from), madrid_midnight(self.to))
    }
}

/// Fecha de Madrid de un instante.
pub(crate) fn madrid_date(instant: DateTime<Utc>) -> NaiveDate {
    instant.with_timezone(&Madrid).date_naive()
}

/// Día anterior al día 1 del mes que está tres meses antes del actual.
pub(crate) fn manga_started_after(now: DateTime<Utc>) -> NaiveDate {
    let start = first_of_month(madrid_date(now)) - Months::new(3);
    start.pred_opt().unwrap_or(start)
}

pub(crate) fn first_of_month(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap_or(date)
}

fn madrid_midnight(date: NaiveDate) -> i64 {
    // Los cambios de hora de Madrid ocurren de madrugada, nunca a las 00:00.
    Madrid
        .from_local_datetime(&date.and_time(chrono::NaiveTime::MIN))
        .earliest()
        .map_or_else(
            || date.and_time(chrono::NaiveTime::MIN).and_utc().timestamp(),
            |midnight| midnight.timestamp(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn madrid(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
        Madrid
            .with_ymd_and_hms(year, month, day, hour, minute, 0)
            .single()
            .unwrap()
            .with_timezone(&Utc)
    }

    fn utc(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn season(season: Season, year: i32) -> AnimeSeason {
        AnimeSeason { season, year }
    }

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn range(from: &str, to: &str) -> DateRange {
        DateRange {
            from: date(from),
            to: date(to),
        }
    }

    #[test]
    fn season_follows_the_month_in_madrid() {
        let cases = [
            (1, Season::Winter),
            (3, Season::Winter),
            (4, Season::Spring),
            (6, Season::Spring),
            (7, Season::Summer),
            (9, Season::Summer),
            (10, Season::Fall),
            (12, Season::Fall),
        ];
        for (month, expected) in cases {
            let now = madrid(2026, month, 15, 12, 0);
            assert_eq!(AnimeSeason::current(now), season(expected, 2026), "{month}");
        }
    }

    #[test]
    fn calculates_current_and_next_season_and_game_windows_for_2026_12_17() {
        let now = utc("2026-12-17T10:00:00Z");
        let current = AnimeSeason::current(now);
        assert_eq!(current, season(Season::Fall, 2026));
        assert_eq!(current.next(), season(Season::Winter, 2027));
        assert_eq!(
            DateRange::for_window(GameWindow::Month, now),
            range("2026-12-01", "2027-01-01")
        );
        assert_eq!(
            DateRange::for_window(GameWindow::Quarter, now),
            range("2027-01-01", "2027-04-01")
        );
    }

    #[test]
    fn year_change_uses_madrid_and_not_utc() {
        // EC-9: 23:30 UTC del 31 de diciembre ya es 2027 en Madrid.
        let now = utc("2026-12-31T23:30:00Z");
        assert_eq!(AnimeSeason::current(now), season(Season::Winter, 2027));
        assert_eq!(
            AnimeSeason::current(now).next(),
            season(Season::Spring, 2027)
        );
        assert_eq!(
            DateRange::for_window(GameWindow::Month, now),
            range("2027-01-01", "2027-02-01")
        );
        assert_eq!(
            DateRange::for_window(GameWindow::Quarter, now),
            range("2027-02-01", "2027-05-01")
        );

        let now = utc("2026-12-31T22:30:00Z");
        assert_eq!(AnimeSeason::current(now), season(Season::Fall, 2026));
        assert_eq!(
            AnimeSeason::current(now).next(),
            season(Season::Winter, 2027)
        );
    }

    #[test]
    fn season_boundaries_around_summer_time() {
        let last_minute = madrid(2027, 3, 31, 23, 59);
        assert_eq!(last_minute, utc("2027-03-31T21:59:00Z"));
        assert_eq!(
            AnimeSeason::current(last_minute),
            season(Season::Winter, 2027)
        );
        assert_eq!(
            AnimeSeason::current(last_minute).next(),
            season(Season::Spring, 2027)
        );

        let first_minute = madrid(2027, 4, 1, 0, 0);
        assert_eq!(
            AnimeSeason::current(first_minute),
            season(Season::Spring, 2027)
        );
        assert_eq!(
            AnimeSeason::current(first_minute).next(),
            season(Season::Summer, 2027)
        );
    }

    #[test]
    fn game_window_timestamps_are_madrid_midnights() {
        let now = utc("2026-12-17T10:00:00Z");
        assert_eq!(
            DateRange::for_window(GameWindow::Month, now).timestamps(),
            (1_796_079_600, 1_798_758_000)
        );
        assert_eq!(
            DateRange::for_window(GameWindow::Quarter, now).timestamps(),
            (1_798_758_000, 1_806_530_400)
        );
    }

    #[test]
    fn madrid_date_converts_late_utc_instants() {
        assert_eq!(madrid_date(utc("2026-12-03T23:30:00Z")), date("2026-12-04"));
        assert_eq!(madrid_date(utc("2026-07-03T22:30:00Z")), date("2026-07-04"));
        assert_eq!(madrid_date(utc("2026-07-03T21:30:00Z")), date("2026-07-03"));
    }

    #[test]
    fn manga_window_starts_three_months_back() {
        assert_eq!(
            manga_started_after(utc("2026-12-17T10:00:00Z")),
            date("2026-08-31")
        );
        assert_eq!(
            manga_started_after(utc("2027-02-10T10:00:00Z")),
            date("2026-10-31")
        );
    }

    #[test]
    fn season_names_match_anilist() {
        assert_eq!(Season::Fall.as_str(), "fall");
        assert_eq!(Season::Winter.anilist(), "WINTER");
        assert_eq!(Season::from_anilist("SUMMER"), Some(Season::Summer));
        assert_eq!(Season::from_anilist("autumn"), None);
        assert_eq!(
            serde_json::to_value(Season::Spring).unwrap(),
            serde_json::json!("spring")
        );
    }

    #[test]
    fn parses_game_window_with_default_and_rejects_others() {
        assert_eq!(GameWindow::parse(None).unwrap(), GameWindow::Month);
        assert_eq!(GameWindow::parse(Some("month")).unwrap(), GameWindow::Month);
        assert_eq!(
            GameWindow::parse(Some("quarter")).unwrap(),
            GameWindow::Quarter
        );
        for raw in ["year", "", "MONTH"] {
            assert!(matches!(
                GameWindow::parse(Some(raw)),
                Err(ApiError::Invalid(detail)) if detail == "Input should be 'month' or 'quarter'"
            ));
        }
    }
}
