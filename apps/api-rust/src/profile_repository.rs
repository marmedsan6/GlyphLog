//! Persistencia de los campos de perfil en la tabla de usuarios de Alembic.

use sqlx::{PgConnection, PgExecutor};
use uuid::Uuid;

use crate::entry_repository::EntryType;

#[derive(sqlx::FromRow)]
pub(crate) struct Profile {
    pub(crate) id: Uuid,
    pub(crate) email: String,
    pub(crate) username: Option<String>,
    pub(crate) avatar_filename: Option<String>,
    pub(crate) bio: Option<String>,
    pub(crate) has_password: bool,
    pub(crate) has_recovery_code: bool,
    pub(crate) google_linked: bool,
    pub(crate) email_verified: bool,
    pub(crate) hidden_types: Vec<EntryType>,
}

pub(crate) async fn find(
    db: &mut PgConnection,
    id: Uuid,
    lock: bool,
) -> Result<Option<Profile>, sqlx::Error> {
    let sql = if lock {
        "SELECT id, email, username, avatar_filename, bio, hashed_password IS NOT NULL AS has_password, provider_id IS NOT NULL AS google_linked, email_verified, recovery_code_hash IS NOT NULL AS has_recovery_code, hidden_types FROM users WHERE id = $1 FOR UPDATE"
    } else {
        "SELECT id, email, username, avatar_filename, bio, hashed_password IS NOT NULL AS has_password, provider_id IS NOT NULL AS google_linked, email_verified, recovery_code_hash IS NOT NULL AS has_recovery_code, hidden_types FROM users WHERE id = $1"
    };
    sqlx::query_as(sql).bind(id).fetch_optional(db).await
}

/// Los tipos que la persona ha apagado en «¿Qué te interesa?».
pub(crate) async fn hidden_types(
    db: impl PgExecutor<'_>,
    id: Uuid,
) -> Result<Vec<EntryType>, sqlx::Error> {
    sqlx::query_scalar("SELECT hidden_types FROM users WHERE id = $1")
        .bind(id)
        .fetch_one(db)
        .await
}

pub(crate) async fn username_taken(
    db: &mut PgConnection,
    username: &str,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM users WHERE lower(username) = lower($1))")
        .bind(username)
        .fetch_one(db)
        .await
}

pub(crate) async fn update(
    db: &mut PgConnection,
    id: Uuid,
    username: Option<&str>,
    bio: Option<&str>,
    hidden_types: &[EntryType],
) -> Result<Profile, sqlx::Error> {
    sqlx::query_as(
        "UPDATE users SET username = COALESCE($2, username), bio = $3,
                          hidden_types = $4,
                          updated_at = now()
         WHERE id = $1 RETURNING id, email, username, avatar_filename, bio,
                   hashed_password IS NOT NULL AS has_password,
                   provider_id IS NOT NULL AS google_linked, email_verified, recovery_code_hash IS NOT NULL AS has_recovery_code, hidden_types",
    )
    .bind(id)
    .bind(username)
    .bind(bio)
    .bind(hidden_types)
    .fetch_one(db)
    .await
}

pub(crate) async fn update_avatar(
    db: &mut PgConnection,
    id: Uuid,
    filename: Option<&str>,
) -> Result<Profile, sqlx::Error> {
    sqlx::query_as(
        "UPDATE users SET avatar_filename = $2, updated_at = now()
         WHERE id = $1 RETURNING id, email, username, avatar_filename, bio,
                   hashed_password IS NOT NULL AS has_password,
                   provider_id IS NOT NULL AS google_linked, email_verified, recovery_code_hash IS NOT NULL AS has_recovery_code, hidden_types",
    )
    .bind(id)
    .bind(filename)
    .fetch_one(db)
    .await
}
