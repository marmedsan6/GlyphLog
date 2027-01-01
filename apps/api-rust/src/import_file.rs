//! Lectura directa de las exportaciones oficiales, sin pasar por el modelo.
//!
//! MyAnimeList y Kitsu comparten formato XML, y el de Kitsu solo trae el id de cada obra; el
//! JSON de AniList, lo mismo. Un modelo se inventaría los títulos: aquí se piden a AniList.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
    time::Instant,
};

use regex::Regex;
use serde::Deserialize;

use crate::{
    catalog_clients::SearchResult,
    entry_repository::{EntryStatus, EntryType, max_entries},
    error::ApiError,
    external_search::ExternalSearchService,
    import_input::ParsedEntry,
};

/// Obras que AniList devuelve por página.
const BATCH: usize = 50;
const MAX_NOTES: usize = 1_000;

/// De quién es el id de cada obra.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ids {
    MyAnimeList,
    AniList,
}

#[derive(Debug, PartialEq)]
struct Row {
    id: Option<i64>,
    title: Option<String>,
    kind: EntryType,
    status: EntryStatus,
    rating: Option<i32>,
    progress: u32,
    total: Option<u32>,
    notes: Option<String>,
}

#[derive(Debug)]
pub(crate) struct ListFile {
    ids: Ids,
    rows: Vec<Row>,
    warnings: Vec<String>,
}

/// `None` si el contenido no es una exportación conocida: lo lee el modelo.
pub(crate) fn read(content: &str) -> Result<Option<ListFile>, ApiError> {
    static WORK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)<anime>(.*?)</anime>|<manga>(.*?)</manga>").expect("regex de obra")
    });
    let content = content.trim_start_matches('\u{feff}').trim();
    let file = if content.contains("<myanimelist>") {
        let mut unknown = 0;
        let rows: Vec<_> = WORK
            .captures_iter(content)
            .filter_map(|found| {
                let (kind, block) = match (found.get(1), found.get(2)) {
                    (Some(block), _) => (EntryType::Anime, block),
                    (_, Some(block)) => (EntryType::Manga, block),
                    _ => return None,
                };
                let row = xml_row(kind, block.as_str());
                unknown += usize::from(row.is_none());
                row
            })
            .collect();
        let mut warnings = Vec::new();
        if !content.contains("</myanimelist>") {
            warnings.push(
                "El fichero está cortado: solo se han leído las obras que están enteras. \
                 Descárgalo otra vez si falta alguna."
                    .into(),
            );
        }
        warnings.extend(unreadable(unknown));
        ListFile {
            ids: Ids::MyAnimeList,
            rows,
            warnings,
        }
    } else if content.starts_with('{') && content.contains("\"series_id\"") {
        anilist(content)?
    } else {
        return Ok(None);
    };
    let max = usize::try_from(max_entries()).unwrap_or(usize::MAX);
    if file.rows.len() > max {
        return Err(ApiError::Invalid(format!(
            "El fichero trae {} obras y una cuenta admite {max}.",
            file.rows.len()
        )));
    }
    Ok(Some(file))
}

fn unreadable(count: usize) -> Option<String> {
    (count > 0).then(|| format!("Obras del fichero que no se han podido leer: {count}."))
}

fn xml_row(kind: EntryType, block: &str) -> Option<Row> {
    let manga = kind == EntryType::Manga;
    let pick = |anime, other| if manga { other } else { anime };
    let number = |name| field(block, name).and_then(|value| value.parse::<u32>().ok());
    // Las exportaciones antiguas llevan el número del estado en lugar del nombre.
    let status = match field(block, "my_status")?.to_lowercase().as_str() {
        "watching" | "reading" | "1" => EntryStatus::Watching,
        "completed" | "2" => EntryStatus::Completed,
        "on-hold" | "on hold" | "3" => EntryStatus::OnHold,
        "dropped" | "4" => EntryStatus::Dropped,
        "plan to watch" | "plan to read" | "6" => EntryStatus::PlanToWatch,
        _ => return None,
    };
    let id = field(block, pick("series_animedb_id", "manga_mangadb_id"))
        .and_then(|value| value.parse().ok())
        .filter(|id| *id > 0);
    let title = field(block, pick("series_title", "manga_title"));
    if id.is_none() && title.is_none() {
        return None;
    }
    Some(Row {
        id,
        title,
        kind,
        status,
        rating: number("my_score")
            .and_then(|score| i32::try_from(score).ok())
            .filter(|score| (1..=10).contains(score)),
        progress: number(pick("my_watched_episodes", "my_read_chapters")).unwrap_or_default(),
        total: number(pick("series_episodes", "manga_chapters")).filter(|total| *total > 0),
        notes: notes(field(block, "my_comments")),
    })
}

/// Texto de una etiqueta, con o sin CDATA; vacío cuenta como ausente.
fn field(block: &str, name: &str) -> Option<String> {
    let start = block.find(&format!("<{name}>"))? + name.len() + 2;
    let end = start + block[start..].find(&format!("</{name}>"))?;
    let value = block[start..end].trim();
    let value = match value
        .strip_prefix("<![CDATA[")
        .and_then(|value| value.strip_suffix("]]>"))
    {
        Some(raw) => raw.trim().to_owned(),
        None => html_escape::decode_html_entities(value).into_owned(),
    };
    Some(value).filter(|value| !value.is_empty())
}

fn notes(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().chars().take(MAX_NOTES).collect::<String>())
        .filter(|value| !value.is_empty())
}

/// Solo lo que hace falta: el fichero trae también el correo y la actividad de la cuenta.
#[derive(Deserialize)]
struct AnilistExport {
    #[serde(default)]
    user: AnilistUser,
    lists: Vec<AnilistRow>,
}

#[derive(Deserialize, Default)]
struct AnilistUser {
    #[serde(default)]
    score_type: Option<u8>,
}

#[derive(Deserialize)]
struct AnilistRow {
    series_id: i64,
    series_type: u8,
    status: u8,
    #[serde(default)]
    score: Option<Score>,
    #[serde(default)]
    progress: Option<u32>,
    #[serde(default)]
    notes: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Score {
    Number(f64),
    Text(String),
}

impl Score {
    fn value(&self) -> f64 {
        match self {
            Self::Number(value) => *value,
            Self::Text(value) => value.trim().parse().unwrap_or_default(),
        }
    }
}

fn anilist(content: &str) -> Result<ListFile, ApiError> {
    let export: AnilistExport = serde_json::from_str(content).map_err(|_| {
        ApiError::Invalid(
            "El fichero de AniList está dañado o incompleto. Descárgalo otra vez y súbelo entero."
                .into(),
        )
    })?;
    let score = |row: &AnilistRow| row.score.as_ref().map_or(0.0, Score::value);
    // AniList no documenta la escala de este fichero. Lo normal es que guarde de 0 a 100 sea
    // cual sea la que ve la persona; si ninguna nota pasa de 10, vale la que tenga elegida.
    let highest = export.lists.iter().map(score).fold(0.0, f64::max);
    let scale = match export.user.score_type {
        _ if highest > 10.0 => 100.0,
        Some(3) if highest <= 5.0 => 5.0,
        Some(4) if highest <= 3.0 => 3.0,
        _ => 10.0,
    };
    let count = export.lists.len();
    let rows: Vec<_> = export
        .lists
        .into_iter()
        .filter_map(|row| {
            let score = score(&row);
            Some(Row {
                id: Some(row.series_id).filter(|id| *id > 0),
                title: None,
                kind: match row.series_type {
                    0 => EntryType::Anime,
                    1 => EntryType::Manga,
                    _ => return None,
                },
                status: match row.status {
                    // 5: la está viendo otra vez.
                    0 | 5 => EntryStatus::Watching,
                    1 => EntryStatus::PlanToWatch,
                    2 => EntryStatus::Completed,
                    3 => EntryStatus::Dropped,
                    4 => EntryStatus::OnHold,
                    _ => return None,
                },
                // Acotada antes de convertir: el fichero puede traer cualquier número.
                rating: (score > 0.0)
                    .then(|| (score * 10.0 / scale).round().clamp(1.0, 10.0) as i32),
                progress: row.progress.unwrap_or_default(),
                total: None,
                notes: notes(row.notes),
            })
        })
        .collect();
    Ok(ListFile {
        ids: Ids::AniList,
        warnings: unreadable(count - rows.len()).into_iter().collect(),
        rows,
    })
}

impl ListFile {
    /// Completa cada obra con su título, año y total de AniList. Sin respuesta se queda con
    /// lo que trae el fichero; lo que no tiene título no se puede importar y se avisa.
    pub(crate) async fn resolve(
        self,
        catalog: &ExternalSearchService,
        deadline: Instant,
    ) -> (Vec<ParsedEntry>, Vec<String>) {
        let mut works = HashMap::new();
        let mut complete = true;
        for kind in [EntryType::Anime, EntryType::Manga] {
            let mut ids: Vec<_> = self
                .rows
                .iter()
                .filter(|row| row.kind == kind)
                .filter_map(|row| row.id)
                .collect::<HashSet<_>>()
                .into_iter()
                .collect();
            ids.sort_unstable();
            for batch in ids.chunks(BATCH) {
                // Un fallo suele ser el límite por minuto de AniList: no se insiste, pero lo
                // que ya se pidió para una importación anterior sigue valiendo.
                let ask = complete && Instant::now() < deadline;
                let mal = self.ids == Ids::MyAnimeList;
                let (found, whole) = catalog.anilist_works(kind, batch, mal, ask).await;
                complete &= whole;
                works.extend(found.into_iter().map(|(id, work)| ((kind, id), work)));
            }
        }

        let mut warnings = self.warnings;
        let mut untitled = 0;
        let entries: Vec<_> = self
            .rows
            .into_iter()
            .filter_map(|row| {
                let work = row.id.and_then(|id| works.get(&(row.kind, id)));
                let entry = entry(row, work);
                untitled += usize::from(entry.is_none());
                entry
            })
            .collect();
        if untitled > 0 {
            warnings.push(if complete {
                format!("Obras del fichero que ya no están en AniList: {untitled}.")
            } else {
                format!(
                    "AniList no ha dado el título de todas: faltan {untitled} obras. Importa \
                     estas y sube otra vez el mismo fichero dentro de unos minutos: las que ya \
                     tengas se omiten."
                )
            });
        } else if entries.is_empty() {
            warnings.push("El fichero no trae ninguna obra.".into());
        }
        (entries, warnings)
    }
}

fn entry(row: Row, work: Option<&SearchResult>) -> Option<ParsedEntry> {
    let title = work.map(|work| work.title.clone()).or(row.title)?;
    let total = row
        .total
        .map(|total| total.to_string())
        .or_else(|| work.and_then(|work| work.progress_total.clone()));
    // Muchas listas marcan la obra como acabada sin apuntar los episodios.
    let progress = match row.progress {
        0 if row.status == EntryStatus::Completed => total.clone(),
        0 => None,
        seen => Some(seen.to_string()),
    };
    Some(ParsedEntry {
        title,
        r#type: row.kind,
        status: row.status,
        rating: row.rating,
        current_progress: progress,
        progress_total: total,
        year: work
            .and_then(|work| work.year)
            .and_then(|year| i32::try_from(year).ok())
            .filter(|year| (1950..=2100).contains(year)),
        notes: row.notes,
        confidence: 1.0,
    })
}

#[cfg(test)]
#[path = "import_file_tests.rs"]
mod tests;
