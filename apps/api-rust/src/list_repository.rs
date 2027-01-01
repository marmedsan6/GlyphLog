//! Consultas de Favoritas y de las listas propias.
//!
//! Las tres clases de lista se leen igual: `MEMBERS` dice qué obras entran en una lista `l`, y
//! sobre eso se cuentan, se sacan las portadas, se paginan o se exportan. Los filtros de una
//! lista automática se aplican aquí, al consultarla: nunca se guarda qué obras entraron.

use sqlx::{PgConnection, types::Json};
use uuid::Uuid;

use crate::{
    entry_repository::{self, EntryListItem, EntryStatus, EntryType},
    session_repository,
};

#[derive(
    serde::Deserialize,
    serde::Serialize,
    utoipa::ToSchema,
    sqlx::Type,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub(crate) enum ListKind {
    /// La tiene todo el mundo: no se crea, no se borra y no se renombra.
    Favorites,
    /// La llena la persona.
    Manual,
    /// Entra lo que cumpla los filtros.
    Auto,
}

/// Lo que tiene que cumplir una obra. Lo que va vacío no filtra.
#[derive(
    serde::Deserialize, serde::Serialize, utoipa::ToSchema, sqlx::FromRow, Debug, Clone, Default,
)]
#[serde(deny_unknown_fields, default)]
pub(crate) struct ListFilters {
    #[sqlx(rename = "filter_type")]
    pub(crate) r#type: Option<EntryType>,
    #[sqlx(rename = "filter_status")]
    pub(crate) status: Option<EntryStatus>,
    #[sqlx(rename = "filter_genre")]
    #[schema(max_length = 100)]
    pub(crate) genre: Option<String>,
    #[sqlx(rename = "filter_min_rating")]
    #[schema(minimum = 1, maximum = 10)]
    pub(crate) min_rating: Option<i16>,
}

#[derive(sqlx::FromRow, Debug, Clone)]
pub(crate) struct List {
    pub(crate) id: Uuid,
    pub(crate) user_id: Uuid,
    pub(crate) name: String,
    pub(crate) kind: ListKind,
    #[sqlx(flatten)]
    pub(crate) filters: ListFilters,
}

impl List {
    /// Las favoritas de una persona. No se guarda en `lists`, pero se consulta como las demás.
    pub(crate) fn favorites(user_id: Uuid) -> Self {
        Self {
            id: Uuid::nil(),
            user_id,
            name: "Favoritas".into(),
            kind: ListKind::Favorites,
            filters: ListFilters::default(),
        }
    }

    /// Una lista automática que aún no se ha creado.
    pub(crate) fn draft(user_id: Uuid, filters: ListFilters) -> Self {
        Self {
            id: Uuid::nil(),
            user_id,
            name: String::new(),
            kind: ListKind::Auto,
            filters,
        }
    }
}

const COLUMNS: &str =
    "id, user_id, name, kind, filter_type, filter_status, filter_genre, filter_min_rating";

/// Una lista que llega en parámetros, con los mismos nombres que tendría en la tabla.
const GIVEN: &str = "SELECT $1::uuid AS id, $2::uuid AS user_id, $3::text AS kind,
    $4::entry_type AS filter_type, $5::entry_status AS filter_status,
    $6::text AS filter_genre, $7::smallint AS filter_min_rating";

/// Las obras de la lista `l` y su sitio en ella: lo último añadido va primero.
///
/// Cada rama exige `user_id`, también la manual: aunque alguien lograra colar una obra ajena en
/// `list_entries`, no saldría.
const MEMBERS: &str = "
    SELECT e.id AS entry_id, e.favorited_at AS place FROM entries e
    WHERE l.kind = 'favorites' AND e.user_id = l.user_id AND e.favorited_at IS NOT NULL
    UNION ALL
    SELECT e.id, m.added_at FROM list_entries m JOIN entries e ON e.id = m.entry_id
    WHERE l.kind = 'manual' AND m.list_id = l.id AND e.user_id = l.user_id
    UNION ALL
    SELECT e.id, e.created_at FROM entries e
    WHERE l.kind = 'auto' AND e.user_id = l.user_id
        AND (l.filter_type IS NULL OR e.type = l.filter_type)
        AND (l.filter_status IS NULL OR e.status = l.filter_status)
        AND (l.filter_min_rating IS NULL OR e.rating >= l.filter_min_rating)
        AND (l.filter_genre IS NULL OR e.genres::jsonb ? l.filter_genre)";

/// Cuántas obras tiene una lista y las portadas de las primeras.
#[derive(serde::Serialize, utoipa::ToSchema, sqlx::FromRow, Debug)]
pub(crate) struct ListContents {
    pub(crate) total: i64,
    /// `null` si esa obra no tiene portada.
    #[schema(value_type = Vec<Option<String>>)]
    pub(crate) covers: Json<Vec<Option<String>>>,
}

#[derive(sqlx::FromRow)]
pub(crate) struct ListWithContents {
    #[sqlx(flatten)]
    pub(crate) list: List,
    #[sqlx(flatten)]
    pub(crate) contents: ListContents,
}

fn contents_of(covers: &str) -> String {
    format!(
        "SELECT count(*) AS total,
            COALESCE(jsonb_agg(e.cover_image ORDER BY found.place DESC, found.entry_id)
                FILTER (WHERE found.position <= {covers}), '[]') AS covers
         FROM (
            SELECT entry_id, place,
                row_number() OVER (ORDER BY place DESC, entry_id) AS position
            FROM ({MEMBERS}) members
         ) found JOIN entries e ON e.id = found.entry_id"
    )
}

pub(crate) async fn contents(
    db: &mut PgConnection,
    list: &List,
    covers: i64,
) -> sqlx::Result<ListContents> {
    sqlx::query_as(&format!(
        "SELECT c.* FROM ({GIVEN}) l CROSS JOIN LATERAL ({}) c",
        contents_of("$8")
    ))
    .bind(list.id)
    .bind(list.user_id)
    .bind(list.kind)
    .bind(list.filters.r#type)
    .bind(list.filters.status)
    .bind(list.filters.genre.as_deref())
    .bind(list.filters.min_rating)
    .bind(covers)
    .fetch_one(db)
    .await
}

/// Las listas propias con su contenido, en una sola consulta. No incluye Favoritas.
pub(crate) async fn all_with_contents(
    db: &mut PgConnection,
    user: Uuid,
    covers: i64,
) -> sqlx::Result<Vec<ListWithContents>> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS}, c.* FROM lists l CROSS JOIN LATERAL ({}) c
         WHERE l.user_id = $1 ORDER BY l.created_at, l.id",
        contents_of("$2")
    ))
    .bind(user)
    .bind(covers)
    .fetch_all(db)
    .await
}

pub(crate) async fn entries(
    db: &mut PgConnection,
    list: &List,
    limit: i64,
    offset: i64,
) -> sqlx::Result<Vec<EntryListItem>> {
    sqlx::query_as(&format!(
        "{} JOIN (
            SELECT found.* FROM ({GIVEN}) l CROSS JOIN LATERAL ({MEMBERS}) found
         ) member ON member.entry_id = entries.id
         ORDER BY member.place DESC, entries.id LIMIT $8 OFFSET $9",
        entry_repository::LIST_ITEMS
    ))
    .bind(list.id)
    .bind(list.user_id)
    .bind(list.kind)
    .bind(list.filters.r#type)
    .bind(list.filters.status)
    .bind(list.filters.genre.as_deref())
    .bind(list.filters.min_rating)
    .bind(limit)
    .bind(offset)
    .fetch_all(db)
    .await
}

pub(crate) async fn find_owned(
    db: &mut PgConnection,
    id: Uuid,
    user: Uuid,
) -> sqlx::Result<Option<List>> {
    sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM lists WHERE id = $1 AND user_id = $2"
    ))
    .bind(id)
    .bind(user)
    .fetch_optional(db)
    .await
}

/// Cuántas listas tiene ya. Hace esperar a las demás altas de la cuenta: así dos a la vez no
/// pasan las dos por el último hueco.
pub(crate) async fn count_locked(db: &mut PgConnection, user: Uuid) -> sqlx::Result<i64> {
    // Mismo orden que el resto de escrituras: primero la cuenta, que es lo que pide la cascada.
    session_repository::hold_user(db, user).await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::uuid::text, 12))")
        .bind(user)
        .execute(&mut *db)
        .await?;
    sqlx::query_scalar("SELECT count(*) FROM lists WHERE user_id = $1")
        .bind(user)
        .fetch_one(db)
        .await
}

pub(crate) async fn insert(db: &mut PgConnection, list: &List) -> sqlx::Result<()> {
    sqlx::query(&format!(
        "INSERT INTO lists ({COLUMNS}) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"
    ))
    .bind(list.id)
    .bind(list.user_id)
    .bind(&list.name)
    .bind(list.kind)
    .bind(list.filters.r#type)
    .bind(list.filters.status)
    .bind(list.filters.genre.as_deref())
    .bind(list.filters.min_rating)
    .execute(db)
    .await?;
    Ok(())
}

/// Guarda el nombre y los filtros. `false` si no existe o es de otra persona.
pub(crate) async fn update_owned(db: &mut PgConnection, list: &List) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE lists SET name = $3, filter_type = $4, filter_status = $5, filter_genre = $6,
            filter_min_rating = $7
         WHERE id = $1 AND user_id = $2",
    )
    .bind(list.id)
    .bind(list.user_id)
    .bind(&list.name)
    .bind(list.filters.r#type)
    .bind(list.filters.status)
    .bind(list.filters.genre.as_deref())
    .bind(list.filters.min_rating)
    .execute(db)
    .await?;
    Ok(updated.rows_affected() == 1)
}

/// `false` si no existe o es de otra persona.
pub(crate) async fn delete_owned(
    db: &mut PgConnection,
    id: Uuid,
    user: Uuid,
) -> sqlx::Result<bool> {
    let deleted = sqlx::query("DELETE FROM lists WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user)
        .execute(db)
        .await?;
    Ok(deleted.rows_affected() == 1)
}

/// Retiene la lista y la entrada hasta el final de la transacción, para que nadie las borre
/// entre la comprobación y la escritura. `None` si la lista no es suya; `false` si no lo es la
/// entrada.
pub(crate) async fn hold_pair(
    db: &mut PgConnection,
    user: Uuid,
    list: Uuid,
    entry: Uuid,
) -> sqlx::Result<Option<(ListKind, bool)>> {
    session_repository::hold_user(db, user).await?;
    let kind: Option<ListKind> =
        sqlx::query_scalar("SELECT kind FROM lists WHERE id = $1 AND user_id = $2 FOR KEY SHARE")
            .bind(list)
            .bind(user)
            .fetch_optional(&mut *db)
            .await?;
    let Some(kind) = kind else { return Ok(None) };
    let owned = sqlx::query("SELECT 1 FROM entries WHERE id = $1 AND user_id = $2 FOR KEY SHARE")
        .bind(entry)
        .bind(user)
        .execute(db)
        .await?;
    Ok(Some((kind, owned.rows_affected() == 1)))
}

/// Repetirlo no cambia nada. Quien llama ya ha comprobado de quién son las dos.
pub(crate) async fn set_member(
    db: &mut PgConnection,
    list: Uuid,
    entry: Uuid,
    included: bool,
) -> sqlx::Result<()> {
    let query = if included {
        "INSERT INTO list_entries (list_id, entry_id) VALUES ($1, $2) ON CONFLICT DO NOTHING"
    } else {
        "DELETE FROM list_entries WHERE list_id = $1 AND entry_id = $2"
    };
    sqlx::query(query)
        .bind(list)
        .bind(entry)
        .execute(db)
        .await?;
    Ok(())
}

/// `false` si la entrada no existe o es de otra persona. No toca `updated_at`: marcar un corazón
/// no es actividad, y si lo cambiara reordenaría la biblioteca e invalidaría una edición abierta.
pub(crate) async fn set_favorite(
    db: &mut PgConnection,
    user: Uuid,
    entry: Uuid,
    included: bool,
) -> sqlx::Result<bool> {
    session_repository::hold_user(db, user).await?;
    let updated = sqlx::query(
        "UPDATE entries
         SET favorited_at = CASE WHEN $3 THEN COALESCE(favorited_at, clock_timestamp()) END
         WHERE id = $1 AND user_id = $2",
    )
    .bind(entry)
    .bind(user)
    .bind(included)
    .execute(db)
    .await?;
    Ok(updated.rows_affected() == 1)
}

/// Una lista que llena la persona, y si cierta entrada está en ella.
#[derive(serde::Serialize, utoipa::ToSchema, sqlx::FromRow)]
pub(crate) struct ListMembership {
    id: Uuid,
    name: String,
    included: bool,
}

pub(crate) async fn memberships(
    db: &mut PgConnection,
    user: Uuid,
    entry: Uuid,
) -> sqlx::Result<Vec<ListMembership>> {
    sqlx::query_as(
        "SELECT l.id, l.name, EXISTS (
            SELECT 1 FROM list_entries m WHERE m.list_id = l.id AND m.entry_id = $2
         ) AS included
         FROM lists l WHERE l.user_id = $1 AND l.kind = 'manual' ORDER BY l.created_at, l.id",
    )
    .bind(user)
    .bind(entry)
    .fetch_all(db)
    .await
}

/// Los géneros que hay en la colección, sin repetir.
pub(crate) async fn genres(db: &mut PgConnection, user: Uuid) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT DISTINCT genre FROM entries e
         CROSS JOIN LATERAL jsonb_array_elements_text(
            CASE WHEN jsonb_typeof(e.genres::jsonb) = 'array' THEN e.genres::jsonb ELSE '[]' END
         ) genre
         WHERE e.user_id = $1 AND genre <> '' AND length(genre) <= 100 ORDER BY genre",
    )
    .bind(user)
    .fetch_all(db)
    .await
}

/// Cada lista propia seguida de sus obras, para la descarga de la cuenta. Las favoritas van
/// marcadas en las entradas.
pub(crate) fn export(
    db: &mut PgConnection,
    user: Uuid,
) -> futures_util::stream::BoxStream<'_, sqlx::Result<crate::account_data_repository::NestedRow>> {
    sqlx::query_as(EXPORT.as_str()).bind(user).fetch(db)
}

static EXPORT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "SELECT is_parent, data FROM (
            SELECT l.created_at AS list_at, l.id AS list_id, TRUE AS is_parent,
                NULL::timestamptz AS place, NULL::uuid AS entry_id,
                json_build_object(
                    'id', l.id, 'name', l.name, 'kind', l.kind,
                    'filters', CASE WHEN l.kind = 'auto' THEN json_build_object(
                        'type', l.filter_type, 'status', l.filter_status,
                        'genre', l.filter_genre, 'min_rating', l.filter_min_rating) END,
                    'created_at', l.created_at)::text AS data
            FROM lists l WHERE l.user_id = $1
            UNION ALL
            SELECT l.created_at, l.id, FALSE, found.place, found.entry_id,
                json_build_object('id', e.id, 'title', e.title)::text
            FROM lists l CROSS JOIN LATERAL ({MEMBERS}) found
            JOIN entries e ON e.id = found.entry_id WHERE l.user_id = $1
         ) found ORDER BY list_at, list_id, is_parent DESC, place DESC, entry_id"
    )
});
