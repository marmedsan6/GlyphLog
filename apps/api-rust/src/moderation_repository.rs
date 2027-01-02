use crate::{
    avatar,
    community::{InboxReport, Person, ReportReason, SuspendedAccount},
    entry_repository::EntryType,
    forum::{ForumInboxReport, ForumTarget},
};
use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
struct Report {
    id: Uuid,
    author_id: Uuid,
    username: String,
    avatar_filename: Option<String>,
    texts: Vec<String>,
    reasons: Vec<ReportReason>,
    reporters: i64,
    work_title: String,
    work_type: EntryType,
    entry_id: Option<Uuid>,
    comment_exists: bool,
    created_at: DateTime<Utc>,
}

pub(crate) async fn reports(db: &mut PgConnection, admin: Uuid) -> sqlx::Result<Vec<InboxReport>> {
    // Salen todas las versiones denunciadas, también cuando ya se ha borrado el comentario o la
    // entrada: si solo saliera la última, bastaría con editarlo para esconder lo anterior.
    let rows = sqlx::query_as::<_, Report>(
        "WITH pending AS (
            SELECT target_id, count(DISTINCT reporter_id) AS reporters,
                array_agg(DISTINCT reason ORDER BY reason) AS reasons,
                max(created_at) AS created_at
            FROM comment_reports WHERE resolved_at IS NULL GROUP BY target_id
         )
         SELECT p.target_id AS id, r.author_id, u.username, u.avatar_filename,
             (SELECT array_agg(v.text ORDER BY v.last DESC) FROM (
                SELECT text, max(created_at) AS last FROM comment_reports
                WHERE target_id = p.target_id AND resolved_at IS NULL GROUP BY text) v) AS texts,
             p.reasons, p.reporters, r.entry_title AS work_title, r.type AS work_type,
             e.id AS entry_id, c.id IS NOT NULL AS comment_exists, p.created_at
         FROM pending p JOIN LATERAL (
            SELECT * FROM comment_reports WHERE target_id = p.target_id AND resolved_at IS NULL
            ORDER BY created_at DESC, id DESC LIMIT 1
         ) r ON true
         JOIN users u ON u.id = r.author_id
         LEFT JOIN entries e ON e.user_id = $1
             AND (e.type, e.external_source, e.external_id) = (r.type, r.external_source, r.external_id)
         LEFT JOIN comments c ON c.id = p.target_id
         ORDER BY p.created_at DESC, p.target_id",
    )
    .bind(admin)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| InboxReport {
            id: r.id,
            author: Person::new(r.author_id, r.username, r.avatar_filename.as_deref()),
            texts: r.texts,
            reasons: r.reasons,
            reporters: r.reporters,
            work_title: r.work_title,
            work_type: r.work_type,
            entry_id: r.entry_id,
            comment_exists: r.comment_exists,
            created_at: r.created_at,
        })
        .collect())
}

pub(crate) async fn suspended(db: &mut PgConnection) -> sqlx::Result<Vec<SuspendedAccount>> {
    let rows = sqlx::query_as::<_, (Uuid, Option<String>, Option<String>, DateTime<Utc>)>(
        "SELECT id, username, avatar_filename, suspended_at FROM users
         WHERE suspended_at IS NOT NULL ORDER BY suspended_at DESC, id",
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(user_id, username, file, suspended_at)| SuspendedAccount {
            user_id,
            username,
            avatar_url: avatar::public_url(user_id, file.as_deref()),
            suspended_at,
        })
        .collect())
}

pub(crate) async fn lock_author(db: &mut PgConnection, target: Uuid) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar(
        "SELECT u.id FROM users u JOIN comment_reports r ON r.author_id = u.id
         WHERE r.target_id = $1 AND r.resolved_at IS NULL LIMIT 1 FOR UPDATE OF u",
    )
    .bind(target)
    .fetch_optional(db)
    .await
}

pub(crate) async fn resolve(
    db: &mut PgConnection,
    target: Uuid,
    seen_until: DateTime<Utc>,
) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "UPDATE comment_reports SET resolved_at = clock_timestamp()
         WHERE target_id = $1 AND resolved_at IS NULL AND created_at <= $2",
    )
    .bind(target)
    .bind(seen_until)
    .execute(db)
    .await?
    .rows_affected()
        > 0)
}

pub(crate) async fn delete_comment(db: &mut PgConnection, target: Uuid) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM comments WHERE id = $1")
        .bind(target)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn suspend(db: &mut PgConnection, author: Uuid) -> sqlx::Result<()> {
    sqlx::query("UPDATE users SET suspended_at = clock_timestamp() WHERE id = $1")
        .bind(author)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn unsuspend(db: &mut PgConnection, user: Uuid) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "UPDATE users SET suspended_at = NULL WHERE id = $1 AND suspended_at IS NOT NULL",
    )
    .bind(user)
    .execute(db)
    .await?
    .rows_affected()
        > 0)
}

/// Lo denunciado del foro, agrupado por publicación o respuesta.
#[derive(sqlx::FromRow)]
struct ForumReportRow {
    id: Uuid,
    kind: ForumTarget,
    author_id: Uuid,
    username: String,
    avatar_filename: Option<String>,
    texts: Vec<String>,
    reasons: Vec<ReportReason>,
    reporters: i64,
    post_id: Uuid,
    post_title: String,
    exists: bool,
    post_exists: bool,
    replies: i64,
    created_at: DateTime<Utc>,
}

pub(crate) async fn forum_reports(db: &mut PgConnection) -> sqlx::Result<Vec<ForumInboxReport>> {
    // Como los comentarios: salen todas las versiones denunciadas, también cuando ya se ha
    // borrado lo denunciado. Si solo saliera la última, bastaría con editarlo.
    let rows = sqlx::query_as::<_, ForumReportRow>(
        "WITH pending AS (
            SELECT target_id, count(DISTINCT reporter_id) AS reporters,
                array_agg(DISTINCT reason ORDER BY reason) AS reasons,
                max(created_at) AS created_at
            FROM forum_reports WHERE resolved_at IS NULL GROUP BY target_id
         )
         SELECT p.target_id AS id, r.kind, r.author_id, u.username, u.avatar_filename,
             (SELECT array_agg(v.text ORDER BY v.last DESC) FROM (
                SELECT text, max(created_at) AS last FROM forum_reports
                WHERE target_id = p.target_id AND resolved_at IS NULL GROUP BY text) v) AS texts,
             p.reasons, p.reporters, r.post_id, r.post_title,
             CASE WHEN r.kind = 'post' THEN fp.id IS NOT NULL ELSE fr.id IS NOT NULL END
                AS \"exists\",
             fp.id IS NOT NULL AS post_exists,
             (SELECT count(*) FROM forum_replies q WHERE q.post_id = r.post_id) AS replies,
             p.created_at
         FROM pending p JOIN LATERAL (
            SELECT * FROM forum_reports WHERE target_id = p.target_id AND resolved_at IS NULL
            ORDER BY created_at DESC, id DESC LIMIT 1
         ) r ON true
         JOIN users u ON u.id = r.author_id
         LEFT JOIN forum_posts fp ON fp.id = r.post_id
         LEFT JOIN forum_replies fr ON r.kind = 'reply' AND fr.id = p.target_id
         ORDER BY p.created_at DESC, p.target_id",
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| ForumInboxReport {
            id: r.id,
            kind: r.kind,
            author: Person::new(r.author_id, r.username, r.avatar_filename.as_deref()),
            texts: r.texts,
            reasons: r.reasons,
            reporters: r.reporters,
            post_id: r.post_id,
            post_title: r.post_title,
            post_exists: r.post_exists,
            exists: r.exists,
            replies: r.replies,
            created_at: r.created_at,
        })
        .collect())
}

/// El autor y el tipo de lo denunciado, con su cuenta bloqueada.
pub(crate) async fn lock_forum_author(
    db: &mut PgConnection,
    target: Uuid,
) -> sqlx::Result<Option<(Uuid, ForumTarget)>> {
    sqlx::query_as(
        "SELECT u.id, r.kind FROM users u
         JOIN forum_reports r ON r.author_id = u.id
         WHERE r.target_id = $1 AND r.resolved_at IS NULL LIMIT 1 FOR UPDATE OF u",
    )
    .bind(target)
    .fetch_optional(db)
    .await
}

pub(crate) async fn resolve_forum(
    db: &mut PgConnection,
    target: Uuid,
    seen_until: DateTime<Utc>,
) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "UPDATE forum_reports SET resolved_at = clock_timestamp()
         WHERE target_id = $1 AND resolved_at IS NULL AND created_at <= $2",
    )
    .bind(target)
    .bind(seen_until)
    .execute(db)
    .await?
    .rows_affected()
        > 0)
}

pub(crate) async fn delete_forum_post(db: &mut PgConnection, target: Uuid) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM forum_posts WHERE id = $1")
        .bind(target)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn delete_forum_reply(db: &mut PgConnection, target: Uuid) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM forum_replies WHERE id = $1")
        .bind(target)
        .execute(db)
        .await?;
    Ok(())
}
