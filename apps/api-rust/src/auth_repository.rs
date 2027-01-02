//! Consultas de usuarios y credenciales Companion.

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub(crate) struct Account {
    pub(crate) id: Uuid,
    pub(crate) email: String,
    pub(crate) hashed_password: Option<String>,
    pub(crate) google_linked: bool,
}

pub(crate) async fn account_by_email(
    pool: &PgPool,
    email: &str,
) -> Result<Option<Account>, sqlx::Error> {
    sqlx::query_as("SELECT id, email, hashed_password, provider_id IS NOT NULL AS google_linked FROM users WHERE email = $1")
        .bind(email)
        .fetch_optional(pool)
        .await
}

pub(crate) async fn google_account(
    pool: &PgPool,
    sub: &str,
) -> Result<Option<Account>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, email, hashed_password, provider_id IS NOT NULL AS google_linked FROM users WHERE provider_id = $1",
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
    recovery_code: Option<&[u8]>,
) -> Result<Account, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO users (id, email, hashed_password, provider, provider_id, recovery_code_hash,email_verified)
         VALUES ($1, $2, $3, $4, $5, $6, $4 = 'google') RETURNING id, email, hashed_password, provider_id IS NOT NULL AS google_linked",
    )
    .bind(Uuid::new_v4())
    .bind(email)
    .bind(hash)
    .bind(provider)
    .bind(provider_id)
    .bind(recovery_code)
    .fetch_one(pool)
    .await
}

/// Bloquea la fila de la persona para cambiar sus credenciales, sus sesiones o borrarla.
///
/// Abrir o renovar una sesión toma `FOR KEY SHARE` sobre esta misma fila, así que
/// espera a que esto termine. Sin ese orden, una renovación simultánea podría dejar
/// viva una sesión que se acaba de mandar cerrar.
pub(crate) async fn lock_user(db: &mut PgConnection, user: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR UPDATE")
        .bind(user)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn password_hash(
    pool: &PgPool,
    user: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT hashed_password FROM users WHERE id = $1")
        .bind(user)
        .fetch_optional(pool)
        .await
        .map(Option::flatten)
}

pub(crate) async fn user_by_recovery_code(
    pool: &PgPool,
    email: &str,
    code: &[u8],
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM users
         WHERE email = $1 AND recovery_code_hash = $2 AND hashed_password IS NOT NULL",
    )
    .bind(email)
    .bind(code)
    .fetch_optional(pool)
    .await
}

/// Canjea el código por la contraseña nueva. `false` si ese código ya no es el vigente.
pub(crate) async fn redeem_recovery_code(
    db: &mut PgConnection,
    user: Uuid,
    used: &[u8],
    password: &str,
    next: &[u8],
) -> Result<bool, sqlx::Error> {
    let updated = sqlx::query(
        "UPDATE users SET hashed_password = $3, recovery_code_hash = $4, updated_at = now(),
                provider_id = CASE WHEN provider = 'local' THEN NULL ELSE provider_id END
         WHERE id = $1 AND recovery_code_hash = $2 AND hashed_password IS NOT NULL",
    )
    .bind(user)
    .bind(used)
    .bind(password)
    .bind(next)
    .execute(db)
    .await?;
    Ok(updated.rows_affected() == 1)
}

/// `current` es el hash ya comprobado: si otra petición lo cambió antes, no se toca nada.
pub(crate) async fn replace_password(
    db: &mut PgConnection,
    user: Uuid,
    current: &str,
    password: &str,
    code: &[u8],
) -> Result<bool, sqlx::Error> {
    let updated = sqlx::query(
        "UPDATE users SET hashed_password = $3, recovery_code_hash = $4, updated_at = now()
         WHERE id = $1 AND hashed_password = $2",
    )
    .bind(user)
    .bind(current)
    .bind(password)
    .bind(code)
    .execute(db)
    .await?;
    Ok(updated.rows_affected() == 1)
}

pub(crate) async fn set_recovery_code(
    pool: &PgPool,
    user: Uuid,
    current_password: &str,
    code: &[u8],
) -> Result<bool, sqlx::Error> {
    let updated = sqlx::query(
        "UPDATE users SET recovery_code_hash = $3, updated_at = now()
         WHERE id = $1 AND hashed_password = $2",
    )
    .bind(user)
    .bind(current_password)
    .bind(code)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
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

/// La persona existe y, si el token dice de qué sesión salió, esa sesión sigue abierta.
pub(crate) async fn session_open(
    db: &mut PgConnection,
    user_id: Uuid,
    session: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT $2::uuid IS NULL OR EXISTS (
             SELECT 1 FROM auth_sessions
             WHERE family_id = $2 AND user_id = $1 AND revoked_at IS NULL)",
    )
    .bind(user_id)
    .bind(session)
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
) -> Result<bool, sqlx::Error> {
    let touched = sqlx::query("UPDATE device_tokens SET last_used_at = $2, expires_at = $3, updated_at = now() WHERE id = $1 AND is_revoked IS FALSE")
        .bind(device_id)
        .bind(used_at)
        .bind(expires_at)
        .execute(db)
        .await?;
    Ok(touched.rows_affected() == 1)
}

pub(crate) async fn link_google(
    db: &mut PgConnection,
    user: Uuid,
    email: &str,
    sub: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE users SET provider_id = $3, email_verified=true
        WHERE id = $1 AND email = $2 AND hashed_password IS NOT NULL AND provider_id IS NULL",
    )
    .bind(user)
    .bind(email)
    .bind(sub)
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub(crate) async fn unlink_google(db: &mut PgConnection, user: Uuid) -> Result<bool, sqlx::Error> {
    let result=sqlx::query("UPDATE users SET provider_id=NULL WHERE id=$1 AND hashed_password IS NOT NULL AND provider='local'").bind(user).execute(db).await?;
    Ok(result.rows_affected() == 1)
}
