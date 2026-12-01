//! Consultas de usuarios y credenciales Companion.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub(crate) struct Device {
    pub(crate) id: Uuid,
    pub(crate) user_id: Uuid,
    pub(crate) expires_at: DateTime<Utc>,
    pub(crate) pairing_code: Option<String>,
}

pub(crate) async fn user_exists(db: &mut PgConnection, user_id: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE id = $1)")
        .bind(user_id)
        .fetch_one(db)
        .await
}

pub(crate) async fn active_device(
    db: &mut PgConnection,
    hash: &str,
) -> Result<Option<Device>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, user_id, expires_at, pairing_code FROM device_tokens
         WHERE token_hash = $1 AND is_revoked IS FALSE",
    )
    .bind(hash)
    .fetch_optional(db)
    .await
}

pub(crate) async fn touch_device(
    db: &mut PgConnection,
    device_id: Uuid,
    used_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE device_tokens SET last_used_at = $2, expires_at = $3, updated_at = now() WHERE id = $1")
        .bind(device_id)
        .bind(used_at)
        .bind(expires_at)
        .execute(db)
        .await?;
    Ok(())
}
