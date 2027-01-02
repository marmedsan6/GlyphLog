//! Acceso a entradas e historial en el esquema de PostgreSQL creado por Alembic.

use std::sync::LazyLock;

use chrono::{DateTime, SecondsFormat, Timelike, Utc};
use futures_util::stream::BoxStream;
use rust_decimal::Decimal;
use serde::{Serialize, Serializer};
use sqlx::{Encode, PgConnection, PgPool, Postgres, QueryBuilder, Type, types::Json};
use uuid::Uuid;

use crate::{
    collection::{EntryCreate, EntryUpdate, ListQuery, SortField, SortOrder, StatusCounts},
    progress::ProgressUnit,
    session_repository,
    work::{SeasonProgress, WorkSeason, serialize_seasons},
};

#[derive(
    serde::Deserialize, utoipa::ToSchema, Serialize, sqlx::Type, Debug, Clone, Copy, PartialEq, Eq,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "entry_status", rename_all = "snake_case")]
pub(crate) enum EntryStatus {
    Watching,
    Completed,
    OnHold,
    Dropped,
    PlanToWatch,
}

#[derive(
    utoipa::ToSchema,
    serde::Deserialize,
    Serialize,
    sqlx::Type,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "entry_type", rename_all = "snake_case")]
pub(crate) enum EntryType {
    Anime,
    Manga,
    Game,
    Series,
    Movie,
}

#[derive(
    serde::Deserialize, utoipa::ToSchema, Serialize, sqlx::Type, Debug, Clone, Copy, PartialEq, Eq,
)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub(crate) enum ReleaseStatus {
    Finished,
    Ongoing,
}

/// Conservamos la identidad consultada para descartar respuestas de una obra anterior.
pub(crate) struct ReleaseLookup {
    pub(crate) kind: EntryType,
    pub(crate) id: String,
    pub(crate) status: Option<ReleaseStatus>,
}

impl EntryType {
    pub(crate) const ALL: [Self; 5] = [
        Self::Anime,
        Self::Manga,
        Self::Game,
        Self::Series,
        Self::Movie,
    ];

    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "anime" => Some(Self::Anime),
            "manga" => Some(Self::Manga),
            "game" => Some(Self::Game),
            "series" => Some(Self::Series),
            "movie" => Some(Self::Movie),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Anime => "anime",
            Self::Manga => "manga",
            Self::Game => "game",
            Self::Series => "series",
            Self::Movie => "movie",
        }
    }

    pub(crate) fn fixed_unit(self) -> ProgressUnit {
        match self {
            Self::Anime | Self::Series => ProgressUnit::Episodes,
            Self::Manga => ProgressUnit::Chapters,
            Self::Game => ProgressUnit::Hours,
            Self::Movie => ProgressUnit::Views,
        }
    }

    /// Una película no se deja a medias: está pendiente, vista o abandonada.
    pub(crate) fn allows(self, status: EntryStatus) -> bool {
        self != Self::Movie || !matches!(status, EntryStatus::Watching | EntryStatus::OnHold)
    }
}

// La columna es VARCHAR con CHECK, no un ENUM de PostgreSQL; se guarda con `Season::as_str`.
pub(crate) use crate::season::Season;

/// Catálogo del que procede el id externo de una entrada.
#[derive(utoipa::ToSchema, Debug, Clone, Copy, PartialEq, Eq)]
#[schema(rename_all = "lowercase")]
pub(crate) enum ExternalSource {
    AniList,
    Igdb,
    Trakt,
}

impl ExternalSource {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "anilist" => Some(Self::AniList),
            "igdb" => Some(Self::Igdb),
            "trakt" => Some(Self::Trakt),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::AniList => "anilist",
            Self::Igdb => "igdb",
            Self::Trakt => "trakt",
        }
    }

    /// AniList cataloga anime y manga; IGDB, juegos; Trakt, series y películas.
    pub(crate) fn for_type(kind: EntryType) -> Self {
        match kind {
            EntryType::Anime | EntryType::Manga => Self::AniList,
            EntryType::Game => Self::Igdb,
            EntryType::Series | EntryType::Movie => Self::Trakt,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExternalRef {
    pub(crate) source: ExternalSource,
    pub(crate) id: String,
}

impl EntryStatus {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Watching => "watching",
            Self::Completed => "completed",
            Self::OnHold => "on_hold",
            Self::Dropped => "dropped",
            Self::PlanToWatch => "plan_to_watch",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "watching" => Some(Self::Watching),
            "completed" => Some(Self::Completed),
            "on_hold" => Some(Self::OnHold),
            "dropped" => Some(Self::Dropped),
            "plan_to_watch" => Some(Self::PlanToWatch),
            _ => None,
        }
    }
}

#[derive(utoipa::ToSchema, Serialize, sqlx::FromRow)]
#[schema(as = EntryResponse)]
pub(crate) struct Entry {
    pub(crate) id: Uuid,
    user_id: Uuid,
    pub(crate) title: String,
    pub(crate) r#type: EntryType,
    pub(crate) status: EntryStatus,
    #[serde(serialize_with = "serialize_number")]
    #[schema(required)]
    pub(crate) rating: Option<Decimal>,
    #[schema(required)]
    pub(crate) year: Option<i32>,
    #[schema(required)]
    pub(crate) notes: Option<String>,
    #[schema(required)]
    pub(crate) cover_image: Option<String>,
    #[schema(required, value_type = Option<Vec<String>>)]
    pub(crate) genres: Option<Json<Vec<String>>>,
    #[schema(required, value_type = Option<Season>)]
    pub(crate) season: Option<String>,
    #[schema(required, value_type = Option<ExternalSource>)]
    pub(crate) external_source: Option<String>,
    #[schema(required)]
    pub(crate) external_id: Option<String>,
    // Option distingue una entrada sin seguimiento de una entrada con progreso igual a cero.
    // Lección de Aprende Rust en https://aprenderust.dev/option
    #[schema(required)]
    pub(crate) progress_unit: Option<ProgressUnit>,
    #[serde(serialize_with = "serialize_number")]
    #[schema(required)]
    pub(crate) progress_total: Option<Decimal>,
    #[serde(serialize_with = "serialize_number")]
    #[schema(required)]
    pub(crate) current_progress: Option<Decimal>,
    pub(crate) has_history: bool,
    pub(crate) is_favorite: bool,
    #[serde(serialize_with = "serialize_timestamp")]
    created_at: DateTime<Utc>,
    #[serde(serialize_with = "serialize_timestamp")]
    pub(crate) updated_at: DateTime<Utc>,
    #[schema(required)]
    pub(crate) release_status: Option<ReleaseStatus>,
    /// Temporadas de una serie del catálogo, en orden y sin especiales. `null` en los demás
    /// tipos y en una serie sin estructura conocida.
    #[serde(serialize_with = "serialize_seasons")]
    #[schema(required, value_type = Option<Vec<SeasonProgress>>)]
    pub(crate) seasons: Option<Json<Vec<WorkSeason>>>,
}

impl Entry {
    /// Total de una serie vinculada, si el catálogo da sus temporadas.
    pub(crate) fn catalog_total(&self) -> Option<Decimal> {
        let seasons = self.seasons.as_ref()?;
        Some(
            seasons
                .iter()
                .map(|season| Decimal::from(season.episodes))
                .sum(),
        )
    }
}

/// ¿Alguna entrada del usuario usa ya esa portada?
pub(crate) async fn owns_cover(
    db: &mut PgConnection,
    user_id: Uuid,
    url: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM entries WHERE user_id = $1 AND cover_image = $2)",
    )
    .bind(user_id)
    .bind(url)
    .fetch_one(db)
    .await
}

pub(crate) async fn enrich_owned(
    db: &mut PgConnection,
    user_id: Uuid,
    entry_id: Uuid,
    searched: (&str, EntryType),
    mut update: EntryUpdate,
) -> Result<(), sqlx::Error> {
    use sqlx::Connection;
    let mut tx = db.begin().await?;
    // El catálogo se consultó sin bloqueo y la entrada pudo cambiar mientras tanto. Con otro
    // título o tipo, lo encontrado es de otra obra.
    if let Some(entry) = lock_owned(&mut tx, entry_id, user_id).await?
        && (entry.title.as_str(), entry.r#type) == searched
    {
        // Lo que ya tiene valor no se pisa: puede haberlo puesto la persona, y sustituir su
        // portada dejaría el archivo publicado sin ninguna entrada que lo cite.
        if entry.cover_image.is_some() {
            update.cover_image = None;
        }
        if entry
            .genres
            .as_ref()
            .is_some_and(|genres| !genres.is_empty())
        {
            update.genres = None;
        }
        update.keep_unknown_catalog_fields(
            entry.r#type,
            entry.season.is_some(),
            entry.external_id.is_some(),
        );
        // Otra entrada puede ser ya esa obra: esta se queda sin vincular, pero con lo demás.
        if let Some(Some(external)) = &update.external_ref
            && has_duplicate(
                &mut tx,
                user_id,
                Some(entry_id),
                entry.r#type,
                "",
                None,
                Some(external),
            )
            .await?
        {
            update.external_ref = None;
            update.release = None;
        }
        let release = update.release.take();
        write_changes(&mut tx, &entry, update, false).await?;
        if let Some(release) = release {
            save_release(&mut tx, &entry, &release).await?;
        }
    }
    tx.commit().await
}

/// Los metadatos de AniList no son actividad del usuario. Un refresco tardío
/// tampoco puede deshacer un final ya confirmado.
pub(crate) async fn save_release(
    db: &mut PgConnection,
    entry: &Entry,
    release: &ReleaseLookup,
) -> sqlx::Result<()> {
    // Una consulta fallida no desmiente lo que ya sabíamos.
    if release.status.is_none() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE entries SET release_status = $3
        WHERE id = $1 AND user_id = $2 AND type = $4
        AND external_source = 'anilist' AND external_id = $5
        AND release_status IS DISTINCT FROM 'finished'
        AND release_status IS DISTINCT FROM $3",
    )
    .bind(entry.id)
    .bind(entry.user_id)
    .bind(release.status)
    .bind(release.kind)
    .bind(&release.id)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(utoipa::ToSchema, Serialize, sqlx::FromRow)]
pub(crate) struct EntryListItem {
    pub(crate) id: Uuid,
    pub(crate) title: String,
    pub(crate) r#type: EntryType,
    pub(crate) status: EntryStatus,
    #[serde(serialize_with = "serialize_number")]
    #[schema(required)]
    pub(crate) rating: Option<Decimal>,
    #[schema(required)]
    pub(crate) year: Option<i32>,
    #[schema(required)]
    pub(crate) cover_image: Option<String>,
    #[schema(required, value_type = Option<Vec<String>>)]
    genres: Option<Json<Vec<String>>>,
    #[schema(required)]
    progress_unit: Option<ProgressUnit>,
    #[serde(serialize_with = "serialize_number")]
    #[schema(required)]
    pub(crate) progress_total: Option<Decimal>,
    #[serde(serialize_with = "serialize_number")]
    #[schema(required)]
    pub(crate) current_progress: Option<Decimal>,
    #[serde(serialize_with = "serialize_timestamp")]
    created_at: DateTime<Utc>,
    #[serde(serialize_with = "serialize_timestamp")]
    updated_at: DateTime<Utc>,
    #[schema(required)]
    release_status: Option<ReleaseStatus>,
    is_favorite: bool,
    /// Temporadas de una serie del catálogo, en orden y sin especiales. `null` en los demás
    /// tipos y en una serie sin estructura conocida.
    #[serde(serialize_with = "serialize_seasons")]
    #[schema(required, value_type = Option<Vec<SeasonProgress>>)]
    pub(crate) seasons: Option<Json<Vec<WorkSeason>>>,
}

#[derive(sqlx::FromRow)]
pub(crate) struct ChatEntry {
    pub(crate) title: String,
    pub(crate) r#type: EntryType,
    pub(crate) status: EntryStatus,
    pub(crate) genres: Option<Json<Vec<String>>>,
    pub(crate) rating: Option<Decimal>,
    pub(crate) year: Option<i32>,
    pub(crate) current_progress: Option<Decimal>,
    pub(crate) progress_total: Option<Decimal>,
    pub(crate) notes: Option<String>,
}

/// Las `limit` que caben en el contexto, en el orden en que se ofrecen al modelo.
pub(crate) async fn chat_entries(
    db: &PgPool,
    user: Uuid,
    limit: usize,
) -> sqlx::Result<Vec<ChatEntry>> {
    sqlx::query_as(
        "SELECT title, type, status, NULLIF(genres::jsonb, 'null'::jsonb) AS genres, rating,
                year, current_progress, progress_total, notes
         FROM entries WHERE user_id = $1
         ORDER BY (status = 'completed' AND rating IS NOT NULL) DESC, COALESCE(rating, 0) DESC,
                  created_at DESC
         LIMIT $2",
    )
    .bind(user)
    .bind(i64::try_from(limit).unwrap_or(i64::MAX))
    .fetch_all(db)
    .await
}

#[derive(sqlx::FromRow)]
pub(crate) struct RecommendationEntry {
    pub(crate) title: String,
    pub(crate) r#type: EntryType,
    pub(crate) status: EntryStatus,
    pub(crate) rating: Option<Decimal>,
    pub(crate) genres: Option<Json<Vec<String>>>,
}

pub(crate) async fn recommendation_entries(
    db: &PgPool,
    user_id: Uuid,
) -> Result<Vec<RecommendationEntry>, sqlx::Error> {
    sqlx::query_as(
        "SELECT title, type, status, rating, NULLIF(genres::jsonb, 'null'::jsonb) AS genres
         FROM entries WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}

pub(crate) async fn youtube_collection_titles(
    db: &PgPool,
    user_id: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    // FastAPI compara la cadena "desc" con un enum y toma la rama ascendente.
    sqlx::query_scalar(
        "SELECT title FROM entries WHERE user_id = $1 ORDER BY created_at ASC LIMIT 1000",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}

/// Las columnas de `EntryListItem`, para la colección y para las listas.
pub(crate) const LIST_ITEMS: &str = "SELECT id, title, type, status, rating, year, cover_image,
        NULLIF(genres::jsonb, 'null'::jsonb) AS genres, progress_unit, progress_total,
        current_progress, created_at, updated_at, release_status::text,
        favorited_at IS NOT NULL AS is_favorite,
        (SELECT NULLIF(w.data->'seasons', '[]'::jsonb) FROM works w
         WHERE entries.type = 'series' AND entries.external_source = 'trakt'
         AND w.source = 'trakt_show' AND w.external_id = entries.external_id) AS seasons
     FROM entries";

pub(crate) async fn list_owned(
    db: &mut PgConnection,
    user_id: Uuid,
    params: &ListQuery,
    offset: i64,
) -> Result<Vec<EntryListItem>, sqlx::Error> {
    let order = match params.sort_by {
        SortField::CreatedAt => "created_at",
        SortField::UpdatedAt => "updated_at",
        SortField::Title => "lower(title)",
        SortField::Rating => "rating",
    };
    let direction = match params.sort_order {
        SortOrder::Ascending => " ASC",
        SortOrder::Descending => " DESC",
    };
    let mut query = QueryBuilder::new(LIST_ITEMS);
    filter_owned(&mut query, user_id, params);
    if let Some(status) = params.status {
        query.push(" AND status = ").push_bind(status);
    }
    query.push(" ORDER BY ").push(order).push(direction);
    if matches!(params.sort_by, SortField::Rating) {
        query.push(" NULLS LAST");
    }
    query
        .push(", id")
        .push(direction)
        .push(" LIMIT ")
        .push_bind(params.limit)
        .push(" OFFSET ")
        .push_bind(offset)
        .build_query_as()
        .fetch_all(db)
        .await
}

pub(crate) async fn status_counts(
    db: &mut PgConnection,
    user_id: Uuid,
    params: &ListQuery,
) -> Result<StatusCounts, sqlx::Error> {
    let mut query = QueryBuilder::new(
        "SELECT
        count(*) FILTER (WHERE status = 'watching') AS watching,
        count(*) FILTER (WHERE status = 'completed') AS completed,
        count(*) FILTER (WHERE status = 'on_hold') AS on_hold,
        count(*) FILTER (WHERE status = 'dropped') AS dropped,
        count(*) FILTER (WHERE status = 'plan_to_watch') AS plan_to_watch FROM entries",
    );
    filter_owned(&mut query, user_id, params);
    query.build_query_as().fetch_one(db).await
}

fn filter_owned(query: &mut QueryBuilder<'_, Postgres>, user_id: Uuid, params: &ListQuery) {
    query.push(" WHERE user_id = ").push_bind(user_id);
    if let Some(kind) = params.entry_type {
        query.push(" AND type = ").push_bind(kind);
    }
    if let Some(search) = &params.search {
        // El parámetro preserva el patrón ILIKE que ya acepta FastAPI.
        query
            .push(" AND title ILIKE ")
            .push_bind(format!("%{search}%"));
    }
}

/// Dos altas a la vez del mismo título, una con año y otra sin él, no chocan en los índices.
/// Quien va a escribir espera aquí a que la persona termine su otra escritura.
async fn lock_duplicates(db: &mut PgConnection, user_id: Uuid) -> sqlx::Result<()> {
    // El INSERT pedirá este bloqueo por la clave foránea. Si espera con el de duplicados,
    // el catálogo puede estar esperando a su vez con la entrada que necesita la cascada.
    session_repository::hold_user(db, user_id).await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::uuid::text, 9))")
        .bind(user_id)
        .execute(db)
        .await?;
    Ok(())
}

/// Si la persona ya tiene la obra. Con dos entradas vinculadas al catálogo decide su id; si a
/// alguna le falta, el título y el año, y un año sin rellenar cuenta como el mismo. Se llama
/// en la transacción que escribe: así nadie se cuela entre la comprobación y la escritura.
pub(crate) async fn has_duplicate(
    db: &mut PgConnection,
    user_id: Uuid,
    except: Option<Uuid>,
    kind: EntryType,
    title: &str,
    year: Option<i32>,
    external: Option<&ExternalRef>,
) -> sqlx::Result<bool> {
    lock_duplicates(db, user_id).await?;
    sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM entries
            WHERE user_id = $1 AND id IS DISTINCT FROM $2 AND type = $3 AND (
                (external_source = $6 AND external_id = $7)
                OR (title = $4 AND (external_id IS NULL OR $7 IS NULL)
                    AND (year IS NULL OR $5 IS NULL OR year = $5))
            )
         )",
    )
    .bind(user_id)
    .bind(except)
    .bind(kind)
    .bind(title)
    .bind(year)
    .bind(external.map(|external| external.source.as_str()))
    .bind(external.map(|external| external.id.as_str()))
    .fetch_one(db)
    .await
}

/// Entradas por cuenta si no se configura otra cosa. La memoria de la API está medida con
/// este máximo y todos los campos al límite: subirlo obliga a volver a medir.
const DEFAULT_MAX_ENTRIES: i64 = 5_000;

pub(crate) fn max_entries() -> i64 {
    static MAX: LazyLock<i64> = LazyLock::new(|| {
        std::env::var("GLYPHLOG_MAX_ENTRIES")
            .ok()
            .and_then(|value| value.trim().parse().ok())
            .filter(|max| *max > 0)
            .unwrap_or(DEFAULT_MAX_ENTRIES)
    });
    *MAX
}

pub(crate) fn collection_full() -> String {
    format!(
        "Has llegado al máximo de {} entradas por cuenta. Borra alguna para añadir otra.",
        max_entries()
    )
}

/// Si cabe otra entrada. Va en la transacción que la crea y después de `has_duplicate` o
/// `import_exists`, que hacen esperar a las demás altas de la cuenta: así dos a la vez no
/// pasan las dos por el último hueco.
pub(crate) async fn has_room(db: &mut PgConnection, user_id: Uuid) -> sqlx::Result<bool> {
    let entries: i64 = sqlx::query_scalar("SELECT count(*) FROM entries WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(db)
        .await?;
    Ok(entries < max_entries())
}

pub(crate) async fn insert_entry(
    db: &mut PgConnection,
    user_id: Uuid,
    data: EntryCreate,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::new_v4();
    insert_entry_with_id(db, id, user_id, &data).await?;
    Ok(id)
}

pub(crate) async fn insert_entry_with_id(
    db: &mut PgConnection,
    id: Uuid,
    user_id: Uuid,
    data: &EntryCreate,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO entries
            (id, user_id, title, type, status, rating, year, notes, cover_image,
                progress_unit, progress_total, current_progress, season, external_source,
                external_id)
         VALUES ($1, $2, $3, $4, $5, $6::text::numeric, $7, $8, $9, $10, $11::text::numeric,
            $15::text::numeric, $12, $13, $14)",
    )
    .bind(id)
    .bind(user_id)
    .bind(&data.title)
    .bind(data.entry_type)
    .bind(data.status)
    .bind(data.rating.map(float_to_numeric))
    .bind(data.year)
    .bind(data.notes.as_deref())
    .bind(data.cover_image.as_deref())
    .bind(data.progress_unit)
    .bind(data.progress_total.map(float_to_numeric))
    .bind(data.season.map(Season::as_str))
    .bind(
        data.external_ref
            .as_ref()
            .map(|external| external.source.as_str()),
    )
    .bind(
        data.external_ref
            .as_ref()
            .map(|external| external.id.as_str()),
    )
    // Una película vista ya nace con su visionado; lo demás, con lo que traiga la importación.
    .bind(float_to_numeric(match data.entry_type {
        EntryType::Movie => f64::from(u8::from(data.status == EntryStatus::Completed)),
        _ => data.current_progress.unwrap_or_default(),
    }))
    .execute(db)
    .await?;
    Ok(())
}

/// Título, tipo, año e id del catálogo de una entrada.
type OwnTitle = (String, EntryType, Option<i32>, Option<String>);

/// Fila a fila: la colección entera no llega a estar en memoria.
pub(crate) fn import_titles(pool: &PgPool, user_id: Uuid) -> BoxStream<'_, sqlx::Result<OwnTitle>> {
    sqlx::query_as("SELECT title, type, year, external_id FROM entries WHERE user_id = $1")
        .bind(user_id)
        .fetch(pool)
}

/// Como `has_duplicate`, pero sin distinguir mayúsculas: con dos obras del catálogo decide su
/// id; si a alguna le falta, el título y el año, y un año que falta cuenta como el mismo.
pub(crate) async fn import_exists(
    db: &mut PgConnection,
    user_id: Uuid,
    normalized_title: &str,
    kind: EntryType,
    year: Option<i32>,
    external: Option<&ExternalRef>,
) -> Result<bool, sqlx::Error> {
    lock_duplicates(db, user_id).await?;
    sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM entries WHERE user_id = $1 AND type = $3 AND (
                (external_source = $5 AND external_id = $6)
                OR (lower(title) = $2 AND (external_id IS NULL OR $6 IS NULL)
                    AND (year IS NULL OR $4 IS NULL OR year = $4))
            )
         )",
    )
    .bind(user_id)
    .bind(normalized_title)
    .bind(kind)
    .bind(year)
    .bind(external.map(|external| external.source.as_str()))
    .bind(external.map(|external| external.id.as_str()))
    .fetch_one(db)
    .await
}

pub(crate) async fn modify_entry(
    db: &mut PgConnection,
    entry: &Entry,
    update: EntryUpdate,
) -> Result<(), sqlx::Error> {
    write_changes(db, entry, update, true).await
}

/// `is_activity` distingue lo que cambia el usuario de lo que completa el catálogo:
/// lo segundo no reordena la biblioteca ni invalida una edición abierta.
async fn write_changes(
    db: &mut PgConnection,
    entry: &Entry,
    update: EntryUpdate,
    is_activity: bool,
) -> Result<(), sqlx::Error> {
    let start = "UPDATE entries SET ";
    let mut query = QueryBuilder::new(start);
    if update.entry_type.is_some_and(|kind| kind != entry.r#type)
        || update.external_ref.as_ref().is_some_and(|external| {
            external.as_ref().map(|reference| reference.id.as_str()) != entry.external_id.as_deref()
        })
    {
        query.push("release_status = NULL, ");
    }
    push_change(
        &mut query,
        "title",
        "",
        update.title.filter(|title| *title != entry.title),
    );
    push_change(
        &mut query,
        "type",
        "",
        update.entry_type.filter(|kind| *kind != entry.r#type),
    );
    push_change(
        &mut query,
        "status",
        "",
        update.status.filter(|status| *status != entry.status),
    );
    push_change(
        &mut query,
        "rating",
        "::text::numeric",
        changed_numeric(update.rating, entry.rating),
    );
    push_change(
        &mut query,
        "year",
        "",
        changed(update.year, entry.year.as_ref()),
    );
    push_change(
        &mut query,
        "notes",
        "",
        changed(update.notes, entry.notes.as_ref()),
    );
    push_change(
        &mut query,
        "cover_image",
        "",
        changed(update.cover_image, entry.cover_image.as_ref()),
    );
    push_change(
        &mut query,
        "genres",
        "",
        changed(update.genres, entry.genres.as_deref()).map(Json),
    );
    push_change(
        &mut query,
        "season",
        "",
        changed(
            update
                .season
                .map(|season| season.map(|season| season.as_str().to_owned())),
            entry.season.as_ref(),
        ),
    );
    let external = update.external_ref.map(|external| match external {
        Some(external) => (Some(external.source.as_str().to_owned()), Some(external.id)),
        None => (None, None),
    });
    push_change(
        &mut query,
        "external_source",
        "",
        changed(
            external.as_ref().map(|(source, _)| source.clone()),
            entry.external_source.as_ref(),
        ),
    );
    push_change(
        &mut query,
        "external_id",
        "",
        changed(external.map(|(_, id)| id), entry.external_id.as_ref()),
    );
    push_change(
        &mut query,
        "progress_unit",
        "",
        changed(update.progress_unit, entry.progress_unit.as_ref()),
    );
    push_change(
        &mut query,
        "progress_total",
        "",
        changed(update.progress_total, entry.progress_total.as_ref()),
    );
    push_change(
        &mut query,
        "current_progress",
        "",
        changed(update.current_progress, entry.current_progress.as_ref()),
    );
    if query.sql() != start {
        query
            .push("updated_at = ")
            .push(if is_activity {
                "GREATEST(clock_timestamp(), updated_at + interval '1 microsecond')"
            } else {
                "updated_at"
            })
            .push(" WHERE id = ")
            .push_bind(entry.id)
            .push(" AND user_id = ")
            .push_bind(entry.user_id)
            .build()
            .execute(db)
            .await?;
    }
    Ok(())
}

fn changed<T: PartialEq>(proposed: Option<Option<T>>, current: Option<&T>) -> Option<Option<T>> {
    proposed.filter(|incoming| incoming.as_ref() != current)
}

fn changed_numeric(
    proposed: Option<Option<f64>>,
    current: Option<Decimal>,
) -> Option<Option<String>> {
    proposed
        .filter(|incoming| match (current, incoming) {
            (None, None) => false,
            (Some(current), Some(value)) => Decimal::from_f64_retain(*value) != Some(current),
            _ => true,
        })
        .map(|incoming| incoming.map(float_to_numeric))
}

fn float_to_numeric(value: f64) -> String {
    // Conserva los decimales del float antes de que PostgreSQL aplique la escala,
    // igual que asyncpg. Por ejemplo, 1.005 queda justo por debajo del punto medio.
    Decimal::from_f64_retain(value).map_or_else(|| value.to_string(), |number| number.to_string())
}

fn push_change<'args, T>(
    query: &mut QueryBuilder<'args, Postgres>,
    column: &'static str,
    cast: &'static str,
    value: Option<T>,
) where
    T: 'args + Encode<'args, Postgres> + Type<Postgres>,
{
    if let Some(value) = value {
        query
            .push(column)
            .push(" = ")
            .push_bind(value)
            .push(cast)
            .push(", ");
    }
}

pub(crate) async fn update_cover(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
    path: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE entries SET cover_image = $3, updated_at = GREATEST(clock_timestamp(), updated_at + interval '1 microsecond')
         WHERE id = $1 AND user_id = $2 AND cover_image IS DISTINCT FROM $3",
    )
    .bind(entry_id)
    .bind(user_id)
    .bind(path)
    .execute(db)
    .await?;
    Ok(())
}

/// `None` si la entrada no existe. Si existe, devuelve la portada que tenía.
pub(crate) async fn delete_owned(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
) -> Result<Option<Option<String>>, sqlx::Error> {
    sqlx::query_scalar(
        "DELETE FROM entries WHERE id = $1 AND user_id = $2 RETURNING cover_image::text",
    )
    .bind(entry_id)
    .bind(user_id)
    .fetch_optional(db)
    .await
}

#[derive(sqlx::FromRow)]
pub(crate) struct ListingRow {
    #[sqlx(flatten)]
    pub entry: Entry,
    pub total: i64,
}

pub(crate) async fn listing(
    db: &PgPool,
    user: Uuid,
    q: &crate::listing_service::ListingQuery,
    limit: i64,
    offset: i64,
) -> sqlx::Result<Vec<ListingRow>> {
    sqlx::query_as(
        "SELECT id,user_id,title,type,status,rating,year,notes,cover_image,
        NULLIF(genres::jsonb,'null'::jsonb) AS genres,season,external_source,external_id,
        progress_unit,progress_total,current_progress,false AS has_history,created_at,updated_at,
        favorited_at IS NOT NULL AS is_favorite,
        release_status::text,NULL::jsonb AS seasons,COUNT(*) OVER() AS total
        FROM entries WHERE user_id=$1 AND type=$2 AND ($3::integer IS NULL OR year=$3)
        AND ($4::text IS NULL OR season=$4) AND ($5::entry_status IS NULL OR status=$5)
        ORDER BY rating DESC NULLS LAST,title,id LIMIT $6 OFFSET $7",
    )
    .bind(user)
    .bind(q.r#type)
    .bind(q.year)
    .bind(q.season.map(Season::as_str))
    .bind(q.status)
    .bind(limit)
    .bind(offset)
    .fetch_all(db)
    .await
}

const OWNED_ENTRY: &str = "
    SELECT e.id, e.user_id, e.title, e.type, e.status, e.rating, e.year, e.notes,
        e.cover_image, NULLIF(e.genres::jsonb, 'null'::jsonb) AS genres,
        e.season, e.external_source, e.external_id, e.progress_unit, e.progress_total, e.current_progress,
        EXISTS (SELECT 1 FROM progress_events p WHERE p.entry_id = e.id) AS has_history,
        e.favorited_at IS NOT NULL AS is_favorite,
        e.created_at, e.updated_at, e.release_status::text,
        (SELECT NULLIF(w.data->'seasons', '[]'::jsonb) FROM works w
         WHERE e.type = 'series' AND e.external_source = 'trakt'
         AND w.source = 'trakt_show' AND w.external_id = e.external_id) AS seasons
    FROM entries e WHERE e.id = $1 AND e.user_id = $2";

pub(crate) async fn find_owned(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
) -> Result<Option<Entry>, sqlx::Error> {
    sqlx::query_as(OWNED_ENTRY)
        .bind(entry_id)
        .bind(user_id)
        .fetch_optional(db)
        .await
}

pub(crate) async fn lock_owned(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
) -> Result<Option<Entry>, sqlx::Error> {
    // La cascada toma users antes que entries. El historial también necesita users
    // por su clave foránea y el catálogo puede esperar al alta de otra entrada.
    if !session_repository::hold_user(db, user_id).await? {
        return Ok(None);
    }
    // El bloqueo evita que dos solicitudes registren el mismo valor previo simultáneamente.
    sqlx::query_as(&format!("{OWNED_ENTRY} FOR UPDATE OF e"))
        .bind(entry_id)
        .bind(user_id)
        .fetch_optional(db)
        .await
}

pub(crate) async fn record_progress(
    db: &mut PgConnection,
    entry: &Entry,
    unit: ProgressUnit,
    note: Option<&str>,
    new_value: Decimal,
    source: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO progress_events
            (id, entry_id, user_id, previous_value, current_value, unit, note, source, event_type, recorded_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'update', clock_timestamp())",
    )
    .bind(Uuid::new_v4())
    .bind(entry.id)
    .bind(entry.user_id)
    .bind(entry.current_progress)
    .bind(new_value)
    .bind(unit)
    .bind(note)
    .bind(source)
    .execute(db)
    .await?;
    Ok(())
}

/// Una película que se añade ya vista: su visionado consta en el historial desde el principio.
pub(crate) async fn record_first_viewing(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
    source: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO progress_events
            (id, entry_id, user_id, previous_value, current_value, unit, source, event_type, recorded_at)
         VALUES ($1, $2, $3, 0, 1, 'views', $4, 'update', clock_timestamp())",
    )
    .bind(Uuid::new_v4())
    .bind(entry_id)
    .bind(user_id)
    .bind(source)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn update_progress(
    db: &mut PgConnection,
    entry_id: Uuid,
    user_id: Uuid,
    new_value: Decimal,
    status: EntryStatus,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE entries SET current_progress = $3, status = $4, updated_at = GREATEST(clock_timestamp(), updated_at + interval '1 microsecond')
         WHERE id = $1 AND user_id = $2",
    )
    .bind(entry_id)
    .bind(user_id)
    .bind(new_value)
    .bind(status)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) fn serialize_number<S: Serializer>(
    value: &Option<Decimal>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    // El dominio usa decimales y el contrato HTTP los entrega como números JSON.
    value.as_ref().map(Decimal::as_f64).serialize(serializer)
}

pub(crate) fn serialize_timestamp<S: Serializer>(
    value: &DateTime<Utc>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let precision = if value.nanosecond() == 0 {
        SecondsFormat::Secs
    } else {
        SecondsFormat::Micros
    };
    serializer.serialize_str(&value.to_rfc3339_opts(precision, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{account_data_repository, auth_repository, support_tests};
    use std::time::Duration;

    fn anime(title: &str) -> EntryCreate {
        EntryCreate::parse(
            [
                ("title".into(), title.into()),
                ("type".into(), "anime".into()),
                ("status".into(), "watching".into()),
            ]
            .into(),
        )
        .unwrap()
    }

    async fn pid(db: &mut PgConnection) -> i32 {
        sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(db)
            .await
            .unwrap()
    }

    async fn wait_until_blocked(db: &PgPool, pid: i32) {
        tokio::time::timeout(Duration::from_secs(5), async {
            while !sqlx::query_scalar::<_, bool>("SELECT cardinality(pg_blocking_pids($1)) > 0")
                .bind(pid)
                .fetch_one(db)
                .await
                .unwrap()
            {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("La escritura no llegó a esperar el bloqueo");
    }

    #[tokio::test]
    #[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
    async fn deleting_an_account_during_import_and_catalog_enrichment_does_not_deadlock() {
        let db = support_tests::database().await;
        let user = support_tests::new_user(&db).await;
        let mut catalog = db.acquire().await.unwrap();
        let id = insert_entry(&mut catalog, user, anime("Frieren"))
            .await
            .unwrap();
        let mut update = EntryUpdate::parse(serde_json::json!({})).unwrap();
        update.external_ref = Some(Some(ExternalRef {
            source: ExternalSource::AniList,
            id: support_tests::new_work_id(),
        }));
        let mut deletion = db.begin().await.unwrap();
        auth_repository::lock_user(&mut deletion, user)
            .await
            .unwrap();
        let mut import = db.begin().await.unwrap();
        let importer = pid(&mut import).await;
        let worker = pid(&mut catalog).await;

        // Antes, el alta esperaba a users con el bloqueo de duplicados, el catálogo
        // esperaba a duplicados con la entrada y la cascada necesitaba esa entrada.
        tokio::join!(
            async {
                import_exists(&mut import, user, "otra", EntryType::Anime, None, None)
                    .await
                    .unwrap();
                insert_entry(&mut import, user, anime("Otra"))
                    .await
                    .unwrap();
                import.commit().await.unwrap();
            },
            async {
                wait_until_blocked(&db, importer).await;
                enrich_owned(
                    &mut catalog,
                    user,
                    id,
                    ("Frieren", EntryType::Anime),
                    update,
                )
                .await
                .unwrap();
            },
            async {
                wait_until_blocked(&db, worker).await;
                account_data_repository::delete(&mut deletion, user)
                    .await
                    .unwrap();
                // La cascada ya ha tomado sus bloqueos. Revertir permite que el alta termine.
                deletion.rollback().await.unwrap();
            }
        );
    }

    #[tokio::test]
    #[ignore = "Requiere GLYPHLOG_TEST_DATABASE_URL con el esquema migrado"]
    async fn deleting_an_account_during_progress_does_not_deadlock() {
        use crate::{entry_service, error::ApiError, progress::ProgressUpdate};

        let db = support_tests::database().await;
        let user = support_tests::new_user(&db).await;
        let id = insert_entry(&mut db.acquire().await.unwrap(), user, anime("Frieren"))
            .await
            .unwrap();
        let mut deletion = db.begin().await.unwrap();
        auth_repository::lock_user(&mut deletion, user)
            .await
            .unwrap();
        let mut progress = db.begin().await.unwrap();
        let writer = pid(&mut progress).await;
        let update = ProgressUpdate::parse(serde_json::json!({"new_value": 1})).unwrap();
        let (result, ()) = tokio::join!(
            entry_service::record_owned(&mut progress, user, "web", id, &update, None),
            async {
                wait_until_blocked(&db, writer).await;
                account_data_repository::delete(&mut deletion, user)
                    .await
                    .unwrap();
                deletion.commit().await.unwrap();
            }
        );
        assert!(matches!(result, Err(ApiError::NotFound)));
    }

    fn entry(season: Option<&str>, external: Option<(&str, &str)>) -> Entry {
        let now = Utc::now();
        Entry {
            id: Uuid::nil(),
            user_id: Uuid::nil(),
            title: "Frieren".into(),
            r#type: EntryType::Anime,
            status: EntryStatus::Watching,
            rating: None,
            year: Some(2026),
            notes: None,
            cover_image: None,
            genres: None,
            season: season.map(str::to_owned),
            external_source: external.map(|(source, _)| source.to_owned()),
            external_id: external.map(|(_, id)| id.to_owned()),
            progress_unit: None,
            progress_total: None,
            current_progress: None,
            has_history: false,
            is_favorite: false,
            created_at: now,
            updated_at: now,
            release_status: None,
            seasons: None,
        }
    }

    #[test]
    fn serialized_entry_always_has_season_and_external_keys() {
        let empty = serde_json::to_value(entry(None, None)).unwrap();
        for key in ["season", "external_source", "external_id"] {
            assert!(
                empty.get(key).is_some_and(serde_json::Value::is_null),
                "{key}"
            );
        }
        let full = serde_json::to_value(entry(Some("fall"), Some(("anilist", "154587")))).unwrap();
        assert_eq!(full["season"], "fall");
        assert_eq!(full["external_source"], "anilist");
        assert_eq!(full["external_id"], "154587");
    }

    #[test]
    fn season_parses_only_anilist_values() {
        for (text, season) in [
            ("winter", Season::Winter),
            ("spring", Season::Spring),
            ("summer", Season::Summer),
            ("fall", Season::Fall),
        ] {
            assert_eq!(Season::parse(text), Some(season));
            assert_eq!(season.as_str(), text);
        }
        assert_eq!(Season::parse("FALL"), None);
        assert_eq!(Season::parse("autumn"), None);
    }
}
