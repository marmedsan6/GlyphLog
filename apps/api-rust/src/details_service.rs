//! Ficha completa: reúne lo que cada catálogo sabe de la obra de una entrada.
//!
//! Cada obra se descarga una vez para todos los usuarios y se reutiliza un día. Si una fuente
//! falla, se enseña lo último guardado; sin nada guardado, su bloque no aparece y la fuente
//! consta en `unavailable`. El seguimiento no depende de nada de esto.

use chrono::{DateTime, TimeDelta, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    auth::{self, JwtVerifier},
    collection::parse_external_id,
    entry_repository::{self, Entry, EntryStatus, EntryType, ExternalSource, Season},
    error::ApiError,
    external_search::ExternalSearchService,
    title_match::normalize_title,
    work::{
        Airing, DetailSource, Link, Person, PlayHours, RatingProvider, RelatedWork, Relation, Work,
    },
    works_repository::{self, OwnedWork, StoredWork},
};

const FRESH: TimeDelta = TimeDelta::hours(24);
/// Al emitirse un episodio se busca el siguiente, pero sin preguntar en cada visita.
const FRESH_AFTER_AIRING: TimeDelta = TimeDelta::hours(1);

/// De dónde sale un bloque, para enlazar y nombrar a la fuente.
#[derive(utoipa::ToSchema, Serialize, Clone)]
pub(crate) struct Attribution {
    source: DetailSource,
    source_url: String,
    fetched_at: DateTime<Utc>,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct EntryDetails {
    #[schema(required)]
    overview: Option<Overview>,
    ratings: Vec<ExternalRating>,
    #[schema(required)]
    episodes: Option<Episodes>,
    #[schema(required)]
    playtime: Option<Playtime>,
    #[schema(required)]
    people: Option<People>,
    #[schema(required)]
    watch: Option<Watch>,
    #[schema(required)]
    related: Option<Related>,
    /// Páginas de la obra en otras webs.
    pages: Vec<Link>,
    /// Fuentes que no han respondido y de las que no hay nada guardado.
    unavailable: Vec<DetailSource>,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct Overview {
    attribution: Attribution,
    /// En inglés: ninguna fuente la da en español.
    #[schema(required)]
    synopsis: Option<String>,
    #[schema(required)]
    banner_image: Option<String>,
    genres: Vec<String>,
    #[schema(required)]
    airing: Option<Airing>,
    /// Obra de la que parte, con el valor de AniList en minúsculas (`manga`, `light_novel`).
    #[schema(required)]
    origin: Option<String>,
    /// Formato de AniList en minúsculas (`tv`, `movie`, `one_shot`).
    #[schema(required)]
    format: Option<String>,
    /// Episodios o capítulos según el catálogo. Puede no coincidir con el de la entrada.
    #[schema(required)]
    total: Option<u32>,
    #[schema(required)]
    volumes: Option<u32>,
    /// Duración de un episodio.
    #[schema(required)]
    minutes: Option<u32>,
    /// Estudio de animación o desarrollador.
    studios: Vec<String>,
    directors: Vec<String>,
    publishers: Vec<String>,
    platforms: Vec<String>,
    game_modes: Vec<String>,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct ExternalRating {
    attribution: Attribution,
    provider: RatingProvider,
    value: f64,
    /// Máximo de la escala original: 10 o 100.
    scale: u8,
    #[schema(required)]
    votes: Option<u64>,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct Episodes {
    attribution: Attribution,
    #[schema(required)]
    total: Option<u32>,
    /// Emitidos hasta ahora. `null` si el catálogo no lo dice.
    #[schema(required)]
    aired: Option<u32>,
    #[schema(required)]
    next_number: Option<u32>,
    #[schema(required)]
    next_airs_at: Option<DateTime<Utc>>,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct Playtime {
    attribution: Attribution,
    hours: PlayHours,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct People {
    attribution: Attribution,
    items: Vec<Person>,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct Watch {
    attribution: Attribution,
    links: Vec<Link>,
    #[schema(required)]
    trailer_url: Option<String>,
}

#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct Related {
    attribution: Attribution,
    items: Vec<RelatedItem>,
}

/// Obra relacionada, con lo necesario para añadirla y la entrada propia si ya la tienes.
#[derive(utoipa::ToSchema, Serialize)]
pub(crate) struct RelatedItem {
    relation: Relation,
    #[serde(rename = "type")]
    entry_type: EntryType,
    title: String,
    #[schema(required)]
    year: Option<i32>,
    #[schema(required)]
    season: Option<Season>,
    #[schema(required)]
    cover_image: Option<String>,
    #[schema(required)]
    progress_total: Option<u32>,
    #[schema(value_type = ExternalSource)]
    external_source: &'static str,
    external_id: String,
    #[schema(required)]
    entry_id: Option<Uuid>,
    #[schema(required)]
    entry_status: Option<EntryStatus>,
}

/// Obra del catálogo que la persona ha elegido para su entrada.
#[derive(utoipa::ToSchema)]
pub(crate) struct CatalogLink {
    /// Id de AniList para anime y manga, o de IGDB para juegos.
    #[schema(pattern = "^[0-9]{1,32}$")]
    external_id: String,
}

impl CatalogLink {
    pub(crate) fn parse(body: Value) -> Result<Self, ApiError> {
        match &body["external_id"] {
            Value::String(id) if !id.is_empty() => Ok(Self {
                external_id: parse_external_id(id.clone()).map_err(ApiError::Invalid)?,
            }),
            _ => Err(ApiError::Invalid(
                "external_id debe ser el identificador de la obra en el catálogo".into(),
            )),
        }
    }
}

pub(crate) async fn entry_details(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    catalog: &ExternalSearchService,
    entry_id: Result<Uuid, ApiError>,
) -> Result<EntryDetails, ApiError> {
    // Solo la web: así ningún dato de catálogo llega por aquí a una IA (RF-21).
    let (user_id, entry) = {
        let mut db = pool.acquire().await?;
        let user_id = auth::authenticate_jwt(&mut db, jwt, token).await?;
        let entry = entry_repository::find_owned(&mut db, entry_id?, user_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        (user_id, entry)
    };
    let kind = entry.r#type;
    let Some(id) = catalog_id(&entry) else {
        return Ok(compose(kind, Vec::new(), &[], Vec::new(), Utc::now()));
    };

    let main_source = DetailSource::from(ExternalSource::for_type(kind));
    let main = load(pool, catalog, main_source, kind, id, None);
    let (main, extra) = if kind == EntryType::Anime && catalog.has_simkl() {
        let simkl = load(pool, catalog, DetailSource::Simkl, kind, id, None);
        let (main, simkl) = tokio::try_join!(main, simkl)?;
        (main, Some((DetailSource::Simkl, simkl)))
    } else {
        let main = main.await?;
        // El id de Steam lo da IGDB. Sin él no se sabe si el juego está allí, y no es un fallo.
        let steam = match main.as_ref().and_then(|row| row.work.steam_id) {
            Some(app) => {
                let row = load(pool, catalog, DetailSource::Steam, kind, id, Some(app)).await?;
                Some((DetailSource::Steam, row))
            }
            None => None,
        };
        (main, steam)
    };
    let mut found = Vec::new();
    let mut unavailable = Vec::new();
    for (source, row) in [Some((main_source, main)), extra].into_iter().flatten() {
        match row {
            Some(row) => found.push((source, row)),
            None => unavailable.push(source),
        }
    }
    let owned = if found.iter().any(|(_, row)| !row.work.related.is_empty()) {
        works_repository::owned_works(pool, user_id).await?
    } else {
        Vec::new()
    };
    Ok(compose(kind, found, &owned, unavailable, Utc::now()))
}

pub(crate) async fn link(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    catalog: &ExternalSearchService,
    request: Result<(Uuid, CatalogLink), ApiError>,
) -> Result<Entry, ApiError> {
    let (user_id, entry_id, external_id, kind) = {
        let mut db = pool.acquire().await?;
        let user_id = auth::authenticate_jwt(&mut db, jwt, token).await?;
        let (entry_id, link) = request?;
        let entry = entry_repository::find_owned(&mut db, entry_id, user_id)
            .await?
            .ok_or(ApiError::NotFound)?;
        (user_id, entry_id, link.external_id, entry.r#type)
    };
    let source = ExternalSource::for_type(kind);
    let row = load(pool, catalog, source.into(), kind, &external_id, None)
        .await?
        .ok_or(ApiError::Unavailable(
            "El catálogo no responde. Inténtalo de nuevo en un minuto.",
        ))?;
    if row.work.url.is_none() {
        return Err(ApiError::Missing("El catálogo no tiene esa obra"));
    }

    let mut tx = pool.begin().await?;
    let entry = entry_repository::lock_owned(&mut tx, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    if entry.r#type != kind {
        return Err(ApiError::EntryModified);
    }
    works_repository::link(&mut tx, entry_id, source, &external_id, &row.work).await?;
    let entry = entry_repository::find_owned(&mut tx, entry_id, user_id)
        .await?
        .ok_or(ApiError::NotFound)?;
    tx.commit().await?;
    Ok(entry)
}

/// Id de la entrada en el catálogo que corresponde a su tipo.
fn catalog_id(entry: &Entry) -> Option<&str> {
    let source = ExternalSource::parse(entry.external_source.as_deref()?)?;
    (source == ExternalSource::for_type(entry.r#type)).then_some(entry.external_id.as_deref()?)
}

/// Lo guardado si es reciente; si no, lo que responda la fuente, y si falla, lo guardado.
/// No retiene ninguna conexión mientras espera a la fuente.
async fn load(
    pool: &PgPool,
    catalog: &ExternalSearchService,
    source: DetailSource,
    kind: EntryType,
    id: &str,
    steam_id: Option<u64>,
) -> Result<Option<StoredWork>, ApiError> {
    let stored = works_repository::find(pool, source, id).await?;
    let now = Utc::now();
    if stored.as_ref().is_some_and(|row| {
        is_fresh(row, now) && (steam_id.is_none() || row.work.steam_id == steam_id)
    }) {
        return Ok(stored.map(|row| of_kind(row, kind)));
    }
    let known = Work {
        steam_id,
        simkl_id: stored.as_ref().and_then(|row| row.work.simkl_id),
        hours: stored.as_ref().and_then(|row| row.work.hours),
        ..Work::default()
    };
    let Ok(work) = catalog.work(source, id, &known).await else {
        return Ok(stored.map(|row| of_kind(row, kind)));
    };
    works_repository::save(pool, source, id, &work, now).await?;
    let row = StoredWork {
        work,
        fetched_at: now,
    };
    Ok(Some(of_kind(row, kind)))
}

/// Una entrada que pasó de anime a manga conserva el id: esa obra ya no es la suya.
fn of_kind(row: StoredWork, kind: EntryType) -> StoredWork {
    match row.work.kind {
        Some(found) if EntryType::from(found) != kind => StoredWork {
            work: Work::default(),
            ..row
        },
        _ => row,
    }
}

fn is_fresh(row: &StoredWork, now: DateTime<Utc>) -> bool {
    let has_aired = row
        .work
        .next_episode
        .is_some_and(|next| next.airs_at <= now);
    now - row.fetched_at < if has_aired { FRESH_AFTER_AIRING } else { FRESH }
}

fn compose(
    kind: EntryType,
    found: Vec<(DetailSource, StoredWork)>,
    owned: &[OwnedWork],
    unavailable: Vec<DetailSource>,
    now: DateTime<Utc>,
) -> EntryDetails {
    let mut details = EntryDetails {
        overview: None,
        ratings: Vec::new(),
        episodes: None,
        playtime: None,
        people: None,
        watch: None,
        related: None,
        pages: Vec::new(),
        unavailable,
    };
    for (source, StoredWork { work, fetched_at }) in found {
        let Some(source_url) = work.url.clone() else {
            continue;
        };
        let attribution = Attribution {
            source,
            source_url,
            fetched_at,
        };
        details
            .ratings
            .extend(work.ratings.iter().map(|rating| ExternalRating {
                attribution: attribution.clone(),
                provider: rating.provider,
                value: rating.value,
                scale: rating.scale,
                votes: rating.votes,
            }));
        details.pages.extend(work.pages.iter().cloned());
        // Simkl y Steam solo aportan notas y enlaces: el resto es de AniList o IGDB.
        if source != DetailSource::from(ExternalSource::for_type(kind)) {
            continue;
        }
        if kind == EntryType::Anime {
            let next = work.upcoming(now);
            let aired = work.aired(now);
            details.episodes = (work.total.is_some() || aired.is_some()).then(|| Episodes {
                attribution: attribution.clone(),
                total: work.total,
                aired,
                next_number: next.map(|next| next.number),
                next_airs_at: next.map(|next| next.airs_at),
            });
        }
        details.playtime = work.hours.map(|hours| Playtime {
            attribution: attribution.clone(),
            hours,
        });
        details.people = (!work.people.is_empty()).then(|| People {
            attribution: attribution.clone(),
            items: work.people,
        });
        details.watch = (!work.watch.is_empty() || work.trailer_url.is_some()).then(|| Watch {
            attribution: attribution.clone(),
            links: work.watch,
            trailer_url: work.trailer_url,
        });
        details.related = (!work.related.is_empty()).then(|| Related {
            attribution: attribution.clone(),
            items: work
                .related
                .into_iter()
                .map(|item| related_item(item, owned))
                .collect(),
        });
        details.overview = Some(Overview {
            attribution,
            synopsis: work.synopsis,
            banner_image: work.banner_image,
            genres: work.genres,
            airing: work.airing,
            origin: work.origin,
            format: work.format,
            total: work.total,
            volumes: work.volumes,
            minutes: work.minutes,
            studios: work.studios,
            directors: work.directors,
            publishers: work.publishers,
            platforms: work.platforms,
            game_modes: work.game_modes,
        });
    }
    details
}

fn related_item(item: RelatedWork, owned: &[OwnedWork]) -> RelatedItem {
    let entry_type = EntryType::from(item.kind);
    let source = ExternalSource::for_type(entry_type);
    // Por id si la entrada lo tiene; las que no, por título, como en la portada.
    let mine = owned
        .iter()
        .filter(|entry| entry.r#type == entry_type)
        .find(|entry| {
            if entry.external_source.as_deref() == Some(source.as_str()) {
                return entry.external_id.as_deref() == Some(&item.external_id);
            }
            let title = normalize_title(&entry.title);
            std::iter::once(&item.title)
                .chain(&item.other_titles)
                .any(|candidate| normalize_title(candidate) == title)
        });
    RelatedItem {
        relation: item.relation,
        entry_type,
        season: item.season.as_deref().and_then(Season::parse),
        title: item.title,
        year: item.year,
        cover_image: item.cover_image,
        progress_total: item.progress_total,
        external_source: source.as_str(),
        external_id: item.external_id,
        entry_id: mine.map(|entry| entry.id),
        entry_status: mine.map(|entry| entry.status),
    }
}
