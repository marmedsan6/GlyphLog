//! Mensajes de «¿Echas algo en falta?» y su buzón.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::feedback_service::{InboxItem, Message};

pub(crate) async fn sent_last_day(db: &mut PgConnection, user: Uuid) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT count(*) FROM feedback
         WHERE user_id = $1 AND created_at > now() - interval '24 hours'",
    )
    .bind(user)
    .fetch_one(db)
    .await
}

pub(crate) async fn insert(
    db: &mut PgConnection,
    user: Uuid,
    message: &Message,
    screenshot: Option<&[u8]>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO feedback
            (id, user_id, kind, message, contact_allowed, page, user_agent, app_version, screenshot)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(message.kind)
    .bind(&message.text)
    .bind(message.contact_allowed)
    .bind(&message.page)
    .bind(&message.user_agent)
    .bind(&message.app_version)
    .bind(screenshot)
    .execute(db)
    .await?;
    Ok(())
}

/// Lo pendiente, primero lo último. El correo solo sale si su dueño dio permiso.
pub(crate) async fn pending(db: &mut PgConnection, limit: i64) -> sqlx::Result<Vec<InboxItem>> {
    sqlx::query_as(
        "SELECT f.id, f.kind, f.message, u.username,
                CASE WHEN f.contact_allowed THEN u.email END AS email,
                f.page, f.user_agent, f.app_version,
                f.screenshot IS NOT NULL AS has_screenshot, f.created_at
         FROM feedback f JOIN users u ON u.id = f.user_id
         WHERE f.done_at IS NULL ORDER BY f.created_at DESC, f.id LIMIT $1",
    )
    .bind(limit)
    .fetch_all(db)
    .await
}

pub(crate) async fn screenshot(db: &mut PgConnection, id: Uuid) -> sqlx::Result<Option<Vec<u8>>> {
    let found: Option<Option<Vec<u8>>> =
        sqlx::query_scalar("SELECT screenshot FROM feedback WHERE id = $1")
            .bind(id)
            .fetch_optional(db)
            .await?;
    Ok(found.flatten())
}

/// `false` si ese mensaje no existe. Repetirlo no cambia la fecha.
pub(crate) async fn mark_done(db: &mut PgConnection, id: Uuid) -> sqlx::Result<bool> {
    let updated =
        sqlx::query("UPDATE feedback SET done_at = COALESCE(done_at, now()) WHERE id = $1")
            .bind(id)
            .execute(db)
            .await?;
    Ok(updated.rows_affected() == 1)
}
