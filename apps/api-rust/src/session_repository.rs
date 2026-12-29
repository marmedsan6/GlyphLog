//! Consultas de las sesiones web con token de refresco (etapa 4).

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub(crate) struct SessionRow {
    pub(crate) id: Uuid,
    pub(crate) user_id: Uuid,
    pub(crate) family_id: Uuid,
    pub(crate) expires_at: DateTime<Utc>,
    pub(crate) rotated_at: Option<DateTime<Utc>>,
    pub(crate) revoked_at: Option<DateTime<Utc>>,
}

pub(crate) async fn insert(
    pool: &PgPool,
    id: Uuid,
    user_id: Uuid,
    family_id: Uuid,
    token_hash: &[u8],
    expires_at: DateTime<Utc>,
    user_agent: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO auth_sessions (id, user_id, family_id, token_hash, expires_at, user_agent)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(user_id)
    .bind(family_id)
    .bind(token_hash)
    .bind(expires_at)
    .bind(user_agent)
    .execute(pool)
    .await?;
    Ok(())
}

pub(crate) async fn by_hash(
    pool: &PgPool,
    token_hash: &[u8],
) -> Result<Option<SessionRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, user_id, family_id, expires_at, rotated_at, revoked_at
         FROM auth_sessions WHERE token_hash = $1",
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await
}

/// Rota un token en una sola sentencia: marca el viejo como usado e inserta el
/// nuevo con la misma familia, o no hace nada.
///
/// De una pieza por dos motivos. El primero es que decide quién rota: solo la
/// petición que consigue poner `rotated_at` se queda con el relevo, así dos
/// pestañas a la vez no abren dos cadenas. El segundo es que si el INSERT
/// fallara después del UPDATE, la familia se quedaría sin ningún token vivo y
/// la persona tendría que volver a entrar.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn rotate(
    pool: &PgPool,
    id: Uuid,
    old_hash: &[u8],
    new_id: Uuid,
    new_hash: &[u8],
    expires_at: DateTime<Utc>,
    now: DateTime<Utc>,
    user_agent: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "WITH claimed AS (
             UPDATE auth_sessions SET rotated_at = $4, last_used_at = $4
             WHERE id = $1 AND token_hash = $2 AND rotated_at IS NULL AND revoked_at IS NULL
             RETURNING user_id, family_id
         )
         INSERT INTO auth_sessions (id, user_id, family_id, token_hash, expires_at, user_agent)
         SELECT $3, user_id, family_id, $5, $6, $7 FROM claimed",
    )
    .bind(id)
    .bind(old_hash)
    .bind(new_id)
    .bind(now)
    .bind(new_hash)
    .bind(expires_at)
    .bind(user_agent)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// La sesión viva de una familia: la que no se ha rotado ni revocado.
pub(crate) async fn alive_in_family(
    pool: &PgPool,
    family_id: Uuid,
) -> Result<Option<SessionRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, user_id, family_id, expires_at, rotated_at, revoked_at
         FROM auth_sessions
         WHERE family_id = $1 AND rotated_at IS NULL AND revoked_at IS NULL
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(family_id)
    .fetch_optional(pool)
    .await
}

pub(crate) async fn revoke_family(
    pool: &PgPool,
    family_id: Uuid,
    now: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE auth_sessions SET revoked_at = $2
         WHERE family_id = $1 AND revoked_at IS NULL",
    )
    .bind(family_id)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(())
}

/// Borra las sesiones caducadas o revocadas antes de la fecha que le pasen.
///
/// Sin esto la tabla crece para siempre: cada renovación deja una fila rotada.
pub(crate) async fn purge(pool: &PgPool, older_than: DateTime<Utc>) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "DELETE FROM auth_sessions
         WHERE expires_at < $1 OR (revoked_at IS NOT NULL AND revoked_at < $1)",
    )
    .bind(older_than)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
