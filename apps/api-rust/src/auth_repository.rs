//! Consultas de usuarios y credenciales Companion.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub(crate) struct Account {
    pub(crate) id: Uuid,
    pub(crate) email: String,
    pub(crate) hashed_password: Option<String>,
    pub(crate) provider: String,
}

pub(crate) async fn account_by_email(
    pool: &PgPool,
    email: &str,
) -> Result<Option<Account>, sqlx::Error> {
    sqlx::query_as("SELECT id, email, hashed_password, provider FROM users WHERE email = $1")
        .bind(email)
        .fetch_optional(pool)
        .await
}

pub(crate) async fn google_account(
    pool: &PgPool,
    sub: &str,
) -> Result<Option<Account>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, email, hashed_password, provider FROM users WHERE provider = 'google' AND provider_id = $1",
    )
    .bind(sub)
    .fetch_optional(pool)
    .await
}

pub(crate) async fn insert_account(
    pool: &PgPool,
    email: &str,
    hash: Option<&str>,
    provider: &str,
    provider_id: Option<&str>,
) -> Result<Account, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO users (id, email, hashed_password, provider, provider_id)
         VALUES ($1, $2, $3, $4, $5) RETURNING id, email, hashed_password, provider",
    )
    .bind(Uuid::new_v4())
    .bind(email)
    .bind(hash)
    .bind(provider)
    .bind(provider_id)
    .fetch_one(pool)
    .await
}

#[derive(sqlx::FromRow)]
pub(crate) struct Device {
    pub(crate) id: Uuid,
    pub(crate) user_id: Uuid,
    pub(crate) expires_at: DateTime<Utc>,
    pub(crate) pairing_code: Option<String>,
    pub(crate) scope: String,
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
        "SELECT id, user_id, expires_at, pairing_code, scope FROM device_tokens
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
