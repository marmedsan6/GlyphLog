//! Datos de una obra tal como los guarda `works` y los enseña la ficha.
//!
//! Cada fuente rellena solo lo que sabe. Lo que falta queda vacío y su bloque no aparece.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize, Serializer};
use sqlx::types::Json;

use crate::entry_repository::{EntryType, ExternalSource, Season};

/// Fuente de un bloque de la ficha.
#[derive(utoipa::ToSchema, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum DetailSource {
    AniList,
    Igdb,
    Simkl,
    Steam,
    Trakt,
}

impl DetailSource {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::AniList => "anilist",
            Self::Igdb => "igdb",
            Self::Simkl => "simkl",
            Self::Steam => "steam",
            Self::Trakt => "trakt",
        }
    }

    /// Origen con el que se guarda en `works`. Trakt numera series y películas por separado, y
    /// las notas de Simkl van con el id de la entrada: sin esto se pisarían unas a otras.
    pub(crate) fn storage(self, kind: EntryType) -> &'static str {
        match (self, kind) {
            (Self::Trakt, EntryType::Movie) => "trakt_film",
            (Self::Trakt, _) => "trakt_show",
            (Self::Simkl, EntryType::Movie) => "simkl_film",
            (Self::Simkl, EntryType::Series) => "simkl_show",
            _ => self.as_str(),
        }
    }
}

impl From<ExternalSource> for DetailSource {
    fn from(source: ExternalSource) -> Self {
        match source {
            ExternalSource::AniList => Self::AniList,
            ExternalSource::Igdb => Self::Igdb,
            ExternalSource::Trakt => Self::Trakt,
        }
    }
}

/// Quién puntúa. Simkl reenvía las notas de IMDb y MyAnimeList; IGDB separa crítica y usuarios.
#[derive(utoipa::ToSchema, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RatingProvider {
    #[serde(rename = "anilist")]
    AniList,
    Simkl,
    Imdb,
    MyAnimeList,
    IgdbCritics,
    IgdbUsers,
    Steam,
    Trakt,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Rating {
    pub(crate) provider: RatingProvider,
    pub(crate) value: f64,
    /// Máximo de su escala original: 10 o 100.
    pub(crate) scale: u8,
    pub(crate) votes: Option<u64>,
}

#[derive(utoipa::ToSchema, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Airing {
    Finished,
    Releasing,
    Upcoming,
    Cancelled,
    Hiatus,
}

#[derive(utoipa::ToSchema, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Person {
    pub(crate) name: String,
    /// Personaje al que pone voz o papel en la obra, como lo escribe el catálogo.
    pub(crate) role: String,
}

#[derive(utoipa::ToSchema, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct Link {
    pub(crate) name: String,
    pub(crate) url: String,
}

#[derive(utoipa::ToSchema, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Relation {
    Source,
    Prequel,
    Sequel,
    Parent,
    SideStory,
    SpinOff,
    Adaptation,
    Alternative,
    Summary,
    Compilation,
    Expansion,
    Dlc,
    Remake,
    Remaster,
    Series,
    /// Se parece, sin ser de la misma saga.
    Similar,
    Other,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct RelatedWork {
    pub(crate) relation: Relation,
    pub(crate) kind: WorkKind,
    pub(crate) external_id: String,
    pub(crate) title: String,
    /// Otros títulos con los que puede estar guardada en una biblioteca.
    pub(crate) other_titles: Vec<String>,
    pub(crate) year: Option<i32>,
    pub(crate) season: Option<String>,
    pub(crate) cover_image: Option<String>,
    pub(crate) progress_total: Option<u32>,
}

/// `EntryType` solo se serializa en las respuestas; aquí hace falta también leerlo del JSON.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum WorkKind {
    Anime,
    Manga,
    Game,
    Series,
    Movie,
}

impl From<WorkKind> for EntryType {
    fn from(kind: WorkKind) -> Self {
        match kind {
            WorkKind::Anime => Self::Anime,
            WorkKind::Manga => Self::Manga,
            WorkKind::Game => Self::Game,
            WorkKind::Series => Self::Series,
            WorkKind::Movie => Self::Movie,
        }
    }
}

/// Temporada tal como se guarda. `pending` son las fechas de los episodios que aún no se
/// habían emitido al descargarla: así lo emitido se sabe siempre al día sin volver a preguntar.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct WorkSeason {
    pub(crate) number: u32,
    pub(crate) episodes: u32,
    pub(crate) pending: Vec<Option<DateTime<Utc>>>,
}

/// Una temporada anunciada sin episodios todavía llega con `episodes` a cero.
#[derive(utoipa::ToSchema, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SeasonProgress {
    pub(crate) number: u32,
    /// Episodios de la temporada, también los anunciados sin emitir.
    pub(crate) episodes: u32,
    /// Episodios emitidos hasta ahora.
    pub(crate) aired: u32,
}

impl WorkSeason {
    pub(crate) fn at(&self, now: DateTime<Utc>) -> SeasonProgress {
        let waiting = self
            .pending
            .iter()
            .filter(|airs_at| airs_at.is_none_or(|airs_at| airs_at > now))
            .count();
        SeasonProgress {
            number: self.number,
            episodes: self.episodes,
            aired: self.episodes.saturating_sub(waiting as u32),
        }
    }
}

/// Episodios emitidos de toda la serie.
pub(crate) fn aired_episodes(seasons: &[WorkSeason], now: DateTime<Utc>) -> u32 {
    seasons.iter().map(|season| season.at(now).aired).sum()
}

pub(crate) fn serialize_seasons<S: Serializer>(
    seasons: &Option<Json<Vec<WorkSeason>>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let now = Utc::now();
    seasons
        .as_ref()
        .map(|seasons| {
            seasons
                .iter()
                .map(|season| season.at(now))
                .collect::<Vec<_>>()
        })
        .serialize(serializer)
}

/// Horas, con decimales, según lo a fondo que se juegue.
#[derive(utoipa::ToSchema, Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlayHours {
    #[schema(required)]
    pub(crate) story: Option<f64>,
    #[schema(required)]
    pub(crate) extras: Option<f64>,
    #[schema(required)]
    pub(crate) complete: Option<f64>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub(crate) struct NextEpisode {
    pub(crate) number: u32,
    pub(crate) airs_at: DateTime<Utc>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct Work {
    /// Página de la obra en la fuente. Sin ella, la fuente no tiene la obra.
    pub(crate) url: Option<String>,
    /// Anime y manga comparten la numeración de AniList: dice de cuál es este id.
    pub(crate) kind: Option<WorkKind>,
    pub(crate) cover_image: Option<String>,
    pub(crate) banner_image: Option<String>,
    pub(crate) synopsis: Option<String>,
    pub(crate) synopsis_in_spanish: bool,
    pub(crate) genres: Vec<String>,
    pub(crate) year: Option<i32>,
    pub(crate) season: Option<String>,
    pub(crate) airing: Option<Airing>,
    pub(crate) origin: Option<String>,
    pub(crate) format: Option<String>,
    pub(crate) total: Option<u32>,
    pub(crate) volumes: Option<u32>,
    pub(crate) minutes: Option<u32>,
    pub(crate) next_episode: Option<NextEpisode>,
    pub(crate) studios: Vec<String>,
    pub(crate) directors: Vec<String>,
    pub(crate) publishers: Vec<String>,
    pub(crate) platforms: Vec<String>,
    pub(crate) game_modes: Vec<String>,
    pub(crate) people: Vec<Person>,
    pub(crate) ratings: Vec<Rating>,
    pub(crate) hours: Option<PlayHours>,
    pub(crate) watch: Vec<Link>,
    pub(crate) trailer_url: Option<String>,
    pub(crate) related: Vec<RelatedWork>,
    /// Páginas de la misma obra en otras webs cuya nota no se puede copiar.
    pub(crate) pages: Vec<Link>,
    pub(crate) simkl_id: Option<u64>,
    /// Lo usa Simkl para encontrar una serie o una película.
    pub(crate) imdb_id: Option<String>,
    /// Solo series: sin especiales y en orden.
    pub(crate) seasons: Vec<WorkSeason>,
    pub(crate) steam_id: Option<u64>,
}

impl Work {
    pub(crate) fn season(&self) -> Option<Season> {
        Season::parse(self.season.as_deref()?)
    }

    /// Un episodio cuya hora ya pasó cuenta como emitido aunque el catálogo no se haya
    /// actualizado todavía.
    pub(crate) fn aired(&self, now: DateTime<Utc>) -> Option<u32> {
        match (&self.next_episode, self.airing) {
            (Some(next), _) if next.airs_at <= now => Some(next.number),
            (Some(next), _) => Some(next.number.saturating_sub(1)),
            (None, Some(Airing::Finished)) => self.total,
            _ => None,
        }
    }

    pub(crate) fn upcoming(&self, now: DateTime<Utc>) -> Option<NextEpisode> {
        self.next_episode.filter(|next| next.airs_at > now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_episode_counts_as_aired_once_its_time_has_passed() {
        let airs_at = "2026-12-29T15:00:00Z".parse().unwrap();
        let work = Work {
            airing: Some(Airing::Releasing),
            total: Some(12),
            next_episode: Some(NextEpisode { number: 8, airs_at }),
            ..Work::default()
        };
        let before = airs_at - chrono::TimeDelta::minutes(1);
        assert_eq!(work.aired(before), Some(7));
        assert!(work.upcoming(before).is_some());
        assert_eq!(work.aired(airs_at), Some(8));
        assert!(work.upcoming(airs_at).is_none());
    }

    #[test]
    fn without_a_schedule_only_a_finished_work_has_every_episode_aired() {
        let work = |airing| Work {
            airing: Some(airing),
            total: Some(12),
            ..Work::default()
        };
        assert_eq!(work(Airing::Finished).aired(Utc::now()), Some(12));
        assert_eq!(work(Airing::Releasing).aired(Utc::now()), None);
    }

    #[test]
    fn a_row_saved_by_an_older_version_can_still_be_read() {
        let work: Work = serde_json::from_str(r#"{"url": "https://anilist.co/anime/1"}"#).unwrap();
        assert_eq!(work.total, None);
        assert!(work.related.is_empty());
    }
}
