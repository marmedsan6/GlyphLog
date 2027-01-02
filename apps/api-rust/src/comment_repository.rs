//! Un comentario pertenece a la obra que tenía la entrada al escribirlo.
use crate::{
    community::{Comment, CommentWrite, Person, ReportReason},
    entry_repository::Entry,
    progress::ProgressUnit,
};
use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    user_id: Uuid,
    username: String,
    avatar_filename: Option<String>,
    recommended: bool,
    text: String,
    progress: Option<f64>,
    progress_unit: Option<ProgressUnit>,
    created_at: DateTime<Utc>,
    edited_at: Option<DateTime<Utc>>,
}

impl From<Row> for Comment {
    fn from(row: Row) -> Self {
        Self {
            id: row.id,
            author: Person::new(row.user_id, row.username, row.avatar_filename.as_deref()),
            recommended: row.recommended,
            text: row.text,
            progress: row.progress,
            progress_unit: row.progress_unit,
            created_at: row.created_at,
            edited_at: row.edited_at,
        }
    }
}

const FIELDS: &str = "c.id, c.user_id, u.username, u.avatar_filename, c.recommended,
    c.text, c.progress::float8, c.progress_unit, c.created_at, c.edited_at";
const CURRENT: &str = "FROM comments c JOIN users u ON u.id = c.user_id
    JOIN entries e ON e.id = c.entry_id AND e.user_id = c.user_id
    AND (e.type, e.external_source, e.external_id) = (c.type, c.external_source, c.external_id)";
const VISIBLE: &str = "c.user_id <> $1 AND u.suspended_at IS NULL
    AND NOT EXISTS (SELECT 1 FROM blocks b
       WHERE (b.blocker_id = $1 AND b.blocked_id = c.user_id)
          OR (b.blocker_id = c.user_id AND b.blocked_id = $1))";

pub(crate) async fn own(
    db: &mut PgConnection,
    user: Uuid,
    entry: Uuid,
) -> sqlx::Result<Option<Comment>> {
    sqlx::query_as::<_, Row>(&format!(
        "SELECT {FIELDS} {CURRENT} WHERE c.user_id = $1 AND c.entry_id = $2"
    ))
    .bind(user)
    .bind(entry)
    .fetch_optional(db)
    .await
    .map(|row| row.map(Into::into))
}

pub(crate) async fn others(
    db: &mut PgConnection,
    user: Uuid,
    entry: &Entry,
    limit: i64,
    offset: i64,
) -> sqlx::Result<(i64, Vec<Comment>)> {
    let from = format!(
        "{CURRENT} WHERE {VISIBLE} AND (c.type, c.external_source, c.external_id) = ($2, $3, $4)"
    );
    let count = sqlx::query_scalar(&format!("SELECT count(*) {from}"))
        .bind(user)
        .bind(entry.r#type)
        .bind(&entry.external_source)
        .bind(&entry.external_id)
        .fetch_one(&mut *db)
        .await?;
    if count <= offset {
        return Ok((count, vec![]));
    }
    let rows = sqlx::query_as::<_, Row>(&format!(
        "SELECT {FIELDS} {from} ORDER BY c.created_at DESC, c.id DESC LIMIT $5 OFFSET $6"
    ))
    .bind(user)
    .bind(entry.r#type)
    .bind(&entry.external_source)
    .bind(&entry.external_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(db)
    .await?;
    Ok((count, rows.into_iter().map(Into::into).collect()))
}

pub(crate) async fn save(
    db: &mut PgConnection,
    user: Uuid,
    entry: &Entry,
    input: CommentWrite,
    editing: bool,
) -> sqlx::Result<()> {
    if editing {
        sqlx::query(
            "UPDATE comments SET recommended = $3, text = $4, progress = $5,
                progress_unit = $6, edited_at = clock_timestamp()
             WHERE user_id = $1 AND entry_id = $2",
        )
        .bind(user)
        .bind(entry.id)
        .bind(input.recommended)
        .bind(input.text)
        .bind(entry.current_progress)
        .bind(entry.progress_unit)
        .execute(db)
        .await?;
    } else {
        // Si cambió el vínculo, las denuncias sobre la obra anterior conservan su propio id.
        delete(db, user, entry.id).await?;
        sqlx::query(
            "INSERT INTO comments(user_id, entry_id, type, external_source, external_id,
                recommended, text, progress, progress_unit)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(user)
        .bind(entry.id)
        .bind(entry.r#type)
        .bind(&entry.external_source)
        .bind(&entry.external_id)
        .bind(input.recommended)
        .bind(input.text)
        .bind(entry.current_progress)
        .bind(entry.progress_unit)
        .execute(db)
        .await?;
    }
    Ok(())
}

pub(crate) async fn delete(db: &mut PgConnection, user: Uuid, entry: Uuid) -> sqlx::Result<bool> {
    Ok(
        sqlx::query("DELETE FROM comments WHERE user_id = $1 AND entry_id = $2")
            .bind(user)
            .bind(entry)
            .execute(db)
            .await?
            .rows_affected()
            > 0,
    )
}

pub(crate) async fn author(db: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT user_id FROM comments WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await
}

pub(crate) async fn report(
    db: &mut PgConnection,
    user: Uuid,
    id: Uuid,
    reason: ReportReason,
) -> sqlx::Result<bool> {
    // La comprobación de visibilidad y la copia leen exactamente la misma versión.
    sqlx::query_scalar(&format!(
        "WITH target AS (
            SELECT c.id, c.user_id, c.text, e.title, c.type, c.external_source, c.external_id
            {CURRENT} WHERE {VISIBLE} AND c.id = $2
         ), saved AS (
            INSERT INTO comment_reports(target_id, reporter_id, author_id, text,
                entry_title, type, external_source, external_id, reason)
            SELECT id, $1, user_id, text, title, type, external_source, external_id, $3 FROM target
            ON CONFLICT(target_id, reporter_id) DO UPDATE SET
                text = excluded.text, entry_title = excluded.entry_title, reason = excluded.reason,
                created_at = clock_timestamp(), resolved_at = NULL
            WHERE comment_reports.text <> excluded.text
         ) SELECT EXISTS(SELECT 1 FROM target)"
    ))
    .bind(user)
    .bind(id)
    .bind(reason)
    .fetch_one(db)
    .await
}
