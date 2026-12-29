//! Consultas de emparejamiento y revocación sobre el esquema de Alembic.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub(crate) struct PendingDevice {
    pub(crate) id: Uuid,
    pub(crate) user_id: Uuid,
    pub(crate) pairing_expires_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
pub(crate) struct ListedDevice {
    pub(crate) id: Uuid,
    pub(crate) device_name: String,
    pub(crate) last_used_at: Option<DateTime<Utc>>,
    pub(crate) is_revoked: bool,
    pub(crate) expires_at: DateTime<Utc>,
    pub(crate) created_at: DateTime<Utc>,
    pub(crate) scope: String,
}

pub(crate) async fn active_count(db: &mut PgConnection, user: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT count(*) FROM device_tokens
         WHERE user_id = $1 AND is_revoked IS FALSE AND pairing_code IS NULL",
    )
    .bind(user)
    .fetch_one(db)
    .await
}

pub(crate) async fn cleanup_expired_codes(
    db: &mut PgConnection,
    now: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_tokens SET is_revoked = TRUE, updated_at = now()
         WHERE pairing_code IS NOT NULL AND pairing_expires_at < $1 AND is_revoked IS FALSE",
    )
    .bind(now)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn insert_pending(
    db: &mut PgConnection,
    user: Uuid,
    code: &str,
    hash: &str,
    code_expiry: DateTime<Utc>,
    token_expiry: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO device_tokens
         (id, user_id, device_name, token_hash, is_revoked, pairing_code, pairing_expires_at, expires_at)
         VALUES ($1, $2, 'Pendiente de activación', $3, FALSE, $4, $5, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(hash)
    .bind(code)
    .bind(code_expiry)
    .bind(token_expiry)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn insert_active(
    db: &mut PgConnection,
    user: Uuid,
    name: &str,
    hash: &str,
    scope: &str,
    token_expiry: DateTime<Utc>,
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO device_tokens
         (id, user_id, device_name, token_hash, is_revoked, expires_at, scope)
         VALUES ($1, $2, $3, $4, FALSE, $5, $6)",
    )
    .bind(id)
    .bind(user)
    .bind(name)
    .bind(hash)
    .bind(token_expiry)
    .bind(scope)
    .execute(db)
    .await?;
    Ok(id)
}

pub(crate) async fn by_code(
    db: &mut PgConnection,
    code: &str,
) -> Result<Option<PendingDevice>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, user_id, pairing_expires_at FROM device_tokens
         WHERE pairing_code = $1 AND is_revoked IS FALSE",
    )
    .bind(code)
    .fetch_optional(db)
    .await
}

pub(crate) async fn activate(
    db: &mut PgConnection,
    device: Uuid,
    name: &str,
    hash: &str,
    expires: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_tokens SET device_name = $2, token_hash = $3, pairing_code = NULL,
         pairing_expires_at = NULL, expires_at = $4, updated_at = now() WHERE id = $1",
    )
    .bind(device)
    .bind(name)
    .bind(hash)
    .bind(expires)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn list(
    db: &mut PgConnection,
    user: Uuid,
) -> Result<Vec<ListedDevice>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, device_name, last_used_at, is_revoked, expires_at, created_at, scope FROM device_tokens
         WHERE user_id = $1 AND is_revoked IS FALSE AND pairing_code IS NULL ORDER BY created_at DESC",
    )
    .bind(user)
    .fetch_all(db)
    .await
}

/// Revoca todos los dispositivos y asistentes, también los códigos sin activar.
pub(crate) async fn revoke_all(db: &mut PgConnection, user: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE device_tokens SET is_revoked = TRUE, updated_at = now()
         WHERE user_id = $1 AND is_revoked IS FALSE",
    )
    .bind(user)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn revoke(
    db: &mut PgConnection,
    id: Uuid,
    user: Uuid,
) -> Result<bool, sqlx::Error> {
    let updated = sqlx::query(
        "UPDATE device_tokens SET is_revoked = TRUE, updated_at = now()
         WHERE id = $1 AND user_id = $2 AND is_revoked IS FALSE",
    )
    .bind(id)
    .bind(user)
    .execute(db)
    .await?;
    Ok(updated.rows_affected() != 0)
}
