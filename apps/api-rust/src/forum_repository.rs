//! Consultas del foro.
//!
//! La visibilidad se escribe una sola vez, aquí, y la usan todas las consultas: la lista, el
//! detalle, las respuestas, los recuentos, la última respuesta y las obras de «Se habla de».
//! También los votos cuentan solo los de cuentas no suspendidas.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    community::{Person, ReportReason},
    entry_repository::EntryType,
    forum::{
        ForumLastReply, ForumPost, ForumQuery, ForumReply, ForumSection, ForumSort,
        ForumTalkedWork, ForumWork,
    },
};

/// Ni lo de una cuenta suspendida ni lo de alguien con quien hay un bloqueo, en cualquiera de los
/// dos sentidos. Lo propio se ve siempre, para poder borrarlo.
const POST_VISIBLE: &str = "p.user_id = $1 OR (u.suspended_at IS NULL
    AND NOT EXISTS (SELECT 1 FROM blocks b
        WHERE (b.blocker_id = $1 AND b.blocked_id = p.user_id)
           OR (b.blocker_id = p.user_id AND b.blocked_id = $1)))";

const REPLY_VISIBLE: &str = "r.user_id = $1 OR (ru.suspended_at IS NULL
    AND NOT EXISTS (SELECT 1 FROM blocks b
        WHERE (b.blocker_id = $1 AND b.blocked_id = r.user_id)
           OR (b.blocker_id = r.user_id AND b.blocked_id = $1)))";

/// Los votos que cuentan: los de una cuenta suspendida no. Se escribe aquí una sola vez porque
/// el recuento y el orden por populares lo necesitan, y un alias no vale dentro de una expresión
/// de `ORDER BY`.
const VOTES: &str = "(SELECT count(*) FROM forum_votes v JOIN users vu ON vu.id = v.user_id
    WHERE v.post_id = p.id AND vu.suspended_at IS NULL)";

fn post_fields() -> String {
    format!(
        "p.id, p.user_id, u.username, u.avatar_filename, p.section, p.title,
         p.text, p.work_type, p.work_source, p.work_external_id, p.work_title, p.work_cover,
         p.created_at, p.edited_at, ({VOTES}) AS votes,
         EXISTS (SELECT 1 FROM forum_votes v WHERE v.post_id = p.id AND v.user_id = $1) AS voted,
         r.total AS replies, r.last_username, r.last_created_at, e.id AS entry_id"
    )
}

const REPLY_FIELDS: &str = "r.id, r.user_id, ru.username, ru.avatar_filename, r.text,
    r.created_at, r.edited_at, r.user_id = p.user_id AS by_post_author";

/// La obra que se guardó al publicar. Es una copia: la entrada puede desaparecer después.
pub(crate) struct Work {
    pub(crate) r#type: EntryType,
    pub(crate) source: String,
    pub(crate) external_id: String,
    pub(crate) title: String,
    pub(crate) cover: Option<String>,
}

#[derive(sqlx::FromRow)]
struct PostRow {
    id: Uuid,
    user_id: Uuid,
    username: String,
    avatar_filename: Option<String>,
    section: ForumSection,
    title: String,
    text: String,
    work_type: Option<EntryType>,
    work_source: Option<String>,
    work_external_id: Option<String>,
    work_title: Option<String>,
    work_cover: Option<String>,
    created_at: DateTime<Utc>,
    edited_at: Option<DateTime<Utc>>,
    votes: i64,
    voted: bool,
    replies: i64,
    last_username: Option<String>,
    last_created_at: Option<DateTime<Utc>>,
    entry_id: Option<Uuid>,
}

impl PostRow {
    fn into_post(self, viewer: Uuid) -> ForumPost {
        let work = match (self.work_type, self.work_source, self.work_external_id) {
            (Some(r#type), Some(external_source), Some(external_id)) => Some(ForumWork {
                r#type,
                external_source,
                external_id,
                title: self.work_title.unwrap_or_default(),
                cover_image: self.work_cover,
                entry_id: self.entry_id,
            }),
            _ => None,
        };
        ForumPost {
            id: self.id,
            own: self.user_id == viewer,
            author: Person::new(self.user_id, self.username, self.avatar_filename.as_deref()),
            section: self.section,
            title: self.title,
            text: self.text,
            work,
            votes: self.votes,
            voted: self.voted,
            replies: self.replies,
            last_reply: self.last_created_at.zip(self.last_username).map(
                |(created_at, username)| ForumLastReply {
                    username,
                    created_at,
                },
            ),
            created_at: self.created_at,
            edited_at: self.edited_at,
        }
    }
}

#[derive(sqlx::FromRow)]
struct ReplyRow {
    id: Uuid,
    user_id: Uuid,
    username: String,
    avatar_filename: Option<String>,
    text: String,
    created_at: DateTime<Utc>,
    edited_at: Option<DateTime<Utc>>,
    by_post_author: bool,
}

impl ReplyRow {
    fn into_reply(self, viewer: Uuid) -> ForumReply {
        ForumReply {
            id: self.id,
            author: Person::new(self.user_id, self.username, self.avatar_filename.as_deref()),
            own: self.user_id == viewer,
            by_post_author: self.by_post_author,
            text: self.text,
            created_at: self.created_at,
            edited_at: self.edited_at,
        }
    }
}

/// La publicación tal y como quedó, para no perder su obra al editar solo el texto.
#[derive(sqlx::FromRow)]
pub(crate) struct PostOwner {
    pub(crate) user_id: Uuid,
    work_type: Option<EntryType>,
    work_source: Option<String>,
    work_external_id: Option<String>,
    work_title: Option<String>,
    work_cover: Option<String>,
}

impl PostOwner {
    pub(crate) fn work(&self) -> Option<Work> {
        Some(Work {
            r#type: self.work_type?,
            source: self.work_source.clone()?,
            external_id: self.work_external_id.clone()?,
            title: self.work_title.clone()?,
            cover: self.work_cover.clone(),
        })
    }
}

#[derive(sqlx::FromRow)]
struct WorkRow {
    post_id: Uuid,
    work_type: EntryType,
    work_external_source: String,
    work_external_id: String,
    work_title: String,
    work_cover: Option<String>,
    entry_id: Option<Uuid>,
}

fn post_from() -> String {
    format!(
        "FROM forum_posts p
         JOIN users u ON u.id = p.user_id
         LEFT JOIN LATERAL (
            SELECT count(*) AS total,
                (array_agg(ru.username ORDER BY r.created_at DESC, r.id DESC))[1] AS last_username,
                (array_agg(r.created_at ORDER BY r.created_at DESC, r.id DESC))[1] AS last_created_at
            FROM forum_replies r JOIN users ru ON ru.id = r.user_id
            WHERE r.post_id = p.id AND ({REPLY_VISIBLE})
         ) r ON true
         LEFT JOIN entries e ON e.user_id = $1 AND e.external_id IS NOT NULL
            AND (e.type, e.external_source, e.external_id)
                = (p.work_type, p.work_source, p.work_external_id)"
    )
}

/// El filtro de la lista y de los recuentos de la portada.
const LIST_FILTER: &str = "($2::text IS NULL OR p.section = $2) AND (NOT $3 OR p.user_id = $1)";

pub(crate) async fn page(
    db: &mut PgConnection,
    user: Uuid,
    query: &ForumQuery,
) -> sqlx::Result<(i64, Vec<ForumPost>)> {
    let total = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM forum_posts p JOIN users u ON u.id = p.user_id
         WHERE ({POST_VISIBLE}) AND {LIST_FILTER}"
    ))
    .bind(user)
    .bind(query.section)
    .bind(query.mine)
    .fetch_one(&mut *db)
    .await?;
    let order = match query.sort {
        // Lo antiguo cede el sitio sin desaparecer y lo recién publicado se ve.
        ForumSort::Popular => format!(
            "({VOTES} + 1) / (EXTRACT(EPOCH FROM (now() - p.created_at)) / 86400 + 3) DESC,
             p.created_at DESC, p.id DESC"
        ),
        ForumSort::Recent => "p.created_at DESC, p.id DESC".to_owned(),
    };
    let rows = sqlx::query_as::<_, PostRow>(&format!(
        "SELECT {} {} WHERE ({POST_VISIBLE}) AND {LIST_FILTER}
         ORDER BY {order} LIMIT $4 OFFSET $5",
        post_fields(),
        post_from()
    ))
    .bind(user)
    .bind(query.section)
    .bind(query.mine)
    .bind(query.limit)
    .bind((query.page - 1).saturating_mul(query.limit))
    .fetch_all(db)
    .await?;
    Ok((
        total,
        rows.into_iter().map(|row| row.into_post(user)).collect(),
    ))
}

pub(crate) async fn post(
    db: &mut PgConnection,
    user: Uuid,
    id: Uuid,
) -> sqlx::Result<Option<ForumPost>> {
    sqlx::query_as::<_, PostRow>(&format!(
        "SELECT {} {} WHERE p.id = $2 AND ({POST_VISIBLE})",
        post_fields(),
        post_from()
    ))
    .bind(user)
    .bind(id)
    .fetch_optional(db)
    .await
    .map(|row| row.map(|row| row.into_post(user)))
}

/// Las publicaciones que se ven, por sección, y cuántas son.
pub(crate) async fn section_counts(
    db: &mut PgConnection,
    user: Uuid,
) -> sqlx::Result<Vec<(ForumSection, i64)>> {
    sqlx::query_as(&format!(
        "SELECT p.section, count(*) FROM forum_posts p JOIN users u ON u.id = p.user_id
         WHERE ({POST_VISIBLE}) GROUP BY p.section"
    ))
    .bind(user)
    .fetch_all(db)
    .await
}

pub(crate) async fn mine(db: &mut PgConnection, user: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM forum_posts WHERE user_id = $1")
        .bind(user)
        .fetch_one(db)
        .await
}

/// Obras distintas de lo que se ve, primero la publicación más reciente.
pub(crate) async fn talked_works(
    db: &mut PgConnection,
    user: Uuid,
    limit: i64,
) -> sqlx::Result<Vec<ForumTalkedWork>> {
    let rows = sqlx::query_as::<_, WorkRow>(&format!(
        "SELECT post_id, work_type, work_external_source, work_external_id, work_title,
            work_cover, entry_id
         FROM (
            SELECT DISTINCT ON (p.work_type, p.work_source, p.work_external_id)
                p.id AS post_id, p.work_type, p.work_source AS work_external_source,
                p.work_external_id, p.work_title, p.work_cover, p.created_at, e.id AS entry_id
            FROM forum_posts p
            JOIN users u ON u.id = p.user_id
            LEFT JOIN entries e ON e.user_id = $1 AND e.external_id IS NOT NULL
                AND (e.type, e.external_source, e.external_id)
                    = (p.work_type, p.work_source, p.work_external_id)
            WHERE ({POST_VISIBLE}) AND p.work_title IS NOT NULL
            ORDER BY p.work_type, p.work_source, p.work_external_id, p.created_at DESC, p.id DESC
         ) works ORDER BY created_at DESC, post_id DESC LIMIT $2"
    ))
    .bind(user)
    .bind(limit)
    .fetch_all(&mut *db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| ForumTalkedWork {
            post_id: row.post_id,
            work: ForumWork {
                r#type: row.work_type,
                external_source: row.work_external_source,
                external_id: row.work_external_id,
                title: row.work_title,
                cover_image: row.work_cover,
                entry_id: row.entry_id,
            },
        })
        .collect())
}

pub(crate) async fn insert_post(
    db: &mut PgConnection,
    user: Uuid,
    section: ForumSection,
    title: &str,
    text: &str,
    work: Option<&Work>,
) -> sqlx::Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO forum_posts(user_id, section, title, text, work_type, work_source,
            work_external_id, work_title, work_cover)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
    )
    .bind(user)
    .bind(section)
    .bind(title)
    .bind(text)
    .bind(work.map(|work| work.r#type))
    .bind(work.map(|work| work.source.as_str()))
    .bind(work.map(|work| work.external_id.as_str()))
    .bind(work.map(|work| work.title.as_str()))
    .bind(work.and_then(|work| work.cover.as_deref()))
    .fetch_one(db)
    .await
}

/// La publicación, bloqueada. Las cuentas se toman antes, nunca después.
pub(crate) async fn lock_post(db: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<PostOwner>> {
    sqlx::query_as(
        "SELECT user_id, work_type, work_source, work_external_id, work_title, work_cover
         FROM forum_posts WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(db)
    .await
}

/// Si quien mira puede ver la publicación. Lo que no se ve responde igual que lo que no existe.
pub(crate) async fn visible(db: &mut PgConnection, user: Uuid, id: Uuid) -> sqlx::Result<bool> {
    sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM forum_posts p JOIN users u ON u.id = p.user_id
         WHERE p.id = $2 AND ({POST_VISIBLE}))"
    ))
    .bind(user)
    .bind(id)
    .fetch_one(db)
    .await
}

/// La publicación que quien mira puede ver, bloqueada: si se borra mientras se espera, no hay fila.
pub(crate) async fn lock_visible_post(
    db: &mut PgConnection,
    user: Uuid,
    id: Uuid,
) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar(&format!(
        "SELECT p.user_id FROM forum_posts p JOIN users u ON u.id = p.user_id
         WHERE p.id = $2 AND ({POST_VISIBLE}) FOR UPDATE OF p"
    ))
    .bind(user)
    .bind(id)
    .fetch_optional(db)
    .await
}

pub(crate) async fn update_post(
    db: &mut PgConnection,
    id: Uuid,
    section: ForumSection,
    title: &str,
    text: &str,
    work: Option<&Work>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE forum_posts SET section = $2, title = $3, text = $4, work_type = $5,
            work_source = $6, work_external_id = $7, work_title = $8, work_cover = $9,
            edited_at = clock_timestamp()
         WHERE id = $1",
    )
    .bind(id)
    .bind(section)
    .bind(title)
    .bind(text)
    .bind(work.map(|work| work.r#type))
    .bind(work.map(|work| work.source.as_str()))
    .bind(work.map(|work| work.external_id.as_str()))
    .bind(work.map(|work| work.title.as_str()))
    .bind(work.and_then(|work| work.cover.as_deref()))
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn delete_post(db: &mut PgConnection, user: Uuid, id: Uuid) -> sqlx::Result<bool> {
    Ok(
        sqlx::query("DELETE FROM forum_posts WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user)
            .execute(db)
            .await?
            .rows_affected()
            > 0,
    )
}

pub(crate) async fn vote(
    db: &mut PgConnection,
    post: Uuid,
    user: Uuid,
    add: bool,
) -> sqlx::Result<()> {
    if add {
        sqlx::query(
            "INSERT INTO forum_votes(post_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(post)
        .bind(user)
        .execute(db)
        .await?;
    } else {
        sqlx::query("DELETE FROM forum_votes WHERE post_id = $1 AND user_id = $2")
            .bind(post)
            .bind(user)
            .execute(db)
            .await?;
    }
    Ok(())
}

pub(crate) async fn post_author(db: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT user_id FROM forum_posts WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await
}

pub(crate) async fn replies(
    db: &mut PgConnection,
    user: Uuid,
    post: Uuid,
    limit: i64,
    offset: i64,
) -> sqlx::Result<(i64, Vec<ForumReply>)> {
    let from = format!(
        "FROM forum_replies r JOIN users ru ON ru.id = r.user_id
         JOIN forum_posts p ON p.id = r.post_id
         WHERE r.post_id = $2 AND ({REPLY_VISIBLE})"
    );
    let total = sqlx::query_scalar(&format!("SELECT count(*) {from}"))
        .bind(user)
        .bind(post)
        .fetch_one(&mut *db)
        .await?;
    if total <= offset {
        return Ok((total, vec![]));
    }
    let rows = sqlx::query_as::<_, ReplyRow>(&format!(
        "SELECT {REPLY_FIELDS} {from} ORDER BY r.created_at, r.id LIMIT $3 OFFSET $4"
    ))
    .bind(user)
    .bind(post)
    .bind(limit)
    .bind(offset)
    .fetch_all(db)
    .await?;
    Ok((
        total,
        rows.into_iter().map(|row| row.into_reply(user)).collect(),
    ))
}

pub(crate) async fn insert_reply(
    db: &mut PgConnection,
    post: Uuid,
    user: Uuid,
    text: &str,
) -> sqlx::Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO forum_replies(post_id, user_id, text) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(post)
    .bind(user)
    .bind(text)
    .fetch_one(db)
    .await
}

/// La respuesta propia, bloqueada.
pub(crate) async fn lock_reply(db: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT user_id FROM forum_replies WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(db)
        .await
}

pub(crate) async fn reply(
    db: &mut PgConnection,
    user: Uuid,
    id: Uuid,
) -> sqlx::Result<Option<ForumReply>> {
    sqlx::query_as::<_, ReplyRow>(&format!(
        "SELECT {REPLY_FIELDS} FROM forum_replies r JOIN users ru ON ru.id = r.user_id
         JOIN forum_posts p ON p.id = r.post_id WHERE r.id = $2"
    ))
    .bind(user)
    .bind(id)
    .fetch_optional(db)
    .await
    .map(|row| row.map(|row| row.into_reply(user)))
}

pub(crate) async fn update_reply(db: &mut PgConnection, id: Uuid, text: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE forum_replies SET text = $2, edited_at = clock_timestamp() WHERE id = $1")
        .bind(id)
        .bind(text)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn delete_reply(
    db: &mut PgConnection,
    user: Uuid,
    id: Uuid,
) -> sqlx::Result<bool> {
    Ok(
        sqlx::query("DELETE FROM forum_replies WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user)
            .execute(db)
            .await?
            .rows_affected()
            > 0,
    )
}

pub(crate) async fn reply_author(db: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT user_id FROM forum_replies WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await
}

/// Copia la versión denunciada. La comprobación de visibilidad y la copia leen lo mismo.
pub(crate) async fn report_post(
    db: &mut PgConnection,
    user: Uuid,
    id: Uuid,
    reason: ReportReason,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(&format!(
        "WITH target AS (
            SELECT p.id, p.user_id, p.title, p.text
            FROM forum_posts p JOIN users u ON u.id = p.user_id
            WHERE p.id = $2 AND ({POST_VISIBLE})
         ), saved AS (
            INSERT INTO forum_reports(target_id, kind, post_id, post_title, reporter_id,
                author_id, text, reason)
            SELECT id, 'post', id, title, $1, user_id, title || E'\n\n' || text, $3 FROM target
            ON CONFLICT (target_id, reporter_id, md5(text)) DO NOTHING
         ) SELECT EXISTS (SELECT 1 FROM target)"
    ))
    .bind(user)
    .bind(id)
    .bind(reason)
    .fetch_one(db)
    .await
}

pub(crate) async fn report_reply(
    db: &mut PgConnection,
    user: Uuid,
    id: Uuid,
    reason: ReportReason,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(&format!(
        "WITH target AS (
            SELECT r.id, r.user_id, r.text, p.id AS post_id, p.title
            FROM forum_replies r
            JOIN users ru ON ru.id = r.user_id
            JOIN forum_posts p ON p.id = r.post_id
            JOIN users u ON u.id = p.user_id
            WHERE r.id = $2 AND ({REPLY_VISIBLE}) AND ({POST_VISIBLE})
         ), saved AS (
            INSERT INTO forum_reports(target_id, kind, post_id, post_title, reporter_id,
                author_id, text, reason)
            SELECT id, 'reply', post_id, title, $1, user_id, text, $3 FROM target
            ON CONFLICT (target_id, reporter_id, md5(text)) DO NOTHING
         ) SELECT EXISTS (SELECT 1 FROM target)"
    ))
    .bind(user)
    .bind(id)
    .bind(reason)
    .fetch_one(db)
    .await
}
