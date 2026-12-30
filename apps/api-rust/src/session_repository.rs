//! Consultas de las sesiones web con token de refresco (etapa 4).

use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool};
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

/// Impide que se cierren sesiones de esta persona hasta que acabe la transacción.
///
/// Es la otra mitad de `auth_repository::lock_user`: se toma antes de tocar
/// `auth_sessions`, siempre en ese orden, para que las dos cosas no se crucen.
/// Devuelve `false` si la cuenta ya no existe.
pub(crate) async fn hold_user(db: &mut PgConnection, user: Uuid) -> Result<bool, sqlx::Error> {
    let found = sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR KEY SHARE")
        .bind(user)
        .execute(db)
        .await?;
    Ok(found.rows_affected() == 1)
}

/// Con `password` (el hash que se acaba de comprobar), la sesión solo se abre si sigue
/// siendo el vigente. Devuelve `false` si no se ha abierto.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn insert(
    db: &mut PgConnection,
    id: Uuid,
    user_id: Uuid,
    family_id: Uuid,
    token_hash: &[u8],
    expires_at: DateTime<Utc>,
    user_agent: Option<&str>,
    password: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let inserted = sqlx::query(
        "INSERT INTO auth_sessions (id, user_id, family_id, token_hash, expires_at, user_agent)
         SELECT $1, u.id, $3, $4, $5, $6 FROM users u
         WHERE u.id = $2 AND ($7::text IS NULL OR u.hashed_password = $7)
         FOR KEY SHARE",
    )
    .bind(id)
    .bind(user_id)
    .bind(family_id)
    .bind(token_hash)
    .bind(expires_at)
    .bind(user_agent)
    .bind(password)
    .execute(db)
    .await?;
    Ok(inserted.rows_affected() == 1)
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
    db: &mut PgConnection,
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
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// La sesión viva de una familia: la que no se ha rotado ni revocado.
pub(crate) async fn alive_in_family(
    db: &mut PgConnection,
    family_id: Uuid,
) -> Result<Option<SessionRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, user_id, family_id, expires_at, rotated_at, revoked_at
         FROM auth_sessions
         WHERE family_id = $1 AND rotated_at IS NULL AND revoked_at IS NULL
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind(family_id)
    .fetch_optional(db)
    .await
}

/// Cierra una sesión de esa persona. `false` si no es suya o ya estaba cerrada.
/// Quien llama tiene que haber bloqueado antes la fila con `lock_user`.
pub(crate) async fn revoke_family(
    db: &mut PgConnection,
    user: Uuid,
    family_id: Uuid,
) -> Result<bool, sqlx::Error> {
    let closed = sqlx::query(
        "UPDATE auth_sessions SET revoked_at = clock_timestamp()
         WHERE family_id = $1 AND user_id = $2 AND revoked_at IS NULL",
    )
    .bind(family_id)
    .bind(user)
    .execute(db)
    .await?;
    Ok(closed.rows_affected() > 0)
}

/// Cierra todas las sesiones de la persona, menos `keep` si se indica.
/// Quien llama tiene que haber bloqueado antes la fila con `lock_user`.
pub(crate) async fn revoke_all(
    db: &mut PgConnection,
    user: Uuid,
    keep: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE auth_sessions SET revoked_at = clock_timestamp()
         WHERE user_id = $1 AND family_id IS DISTINCT FROM $2 AND revoked_at IS NULL",
    )
    .bind(user)
    .bind(keep)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub(crate) struct OpenSession {
    pub(crate) id: Uuid,
    pub(crate) user_agent: Option<String>,
    pub(crate) created_at: DateTime<Utc>,
    pub(crate) last_used_at: DateTime<Utc>,
}

/// Las sesiones que aún se pueden renovar, una por familia. Cada renovación añade una
/// fila: la fecha de entrada sale de la primera y el navegador, de la última.
pub(crate) async fn open_sessions(
    db: &mut PgConnection,
    user: Uuid,
) -> Result<Vec<OpenSession>, sqlx::Error> {
    sqlx::query_as(
        "SELECT family_id AS id, min(created_at) AS created_at, max(last_used_at) AS last_used_at,
                (array_agg(left(user_agent, 500) ORDER BY created_at DESC))[1] AS user_agent
         FROM auth_sessions
         WHERE user_id = $1
         GROUP BY family_id
         HAVING bool_or(rotated_at IS NULL AND revoked_at IS NULL AND expires_at > now())
         ORDER BY max(last_used_at) DESC
         LIMIT 100",
    )
    .bind(user)
    .fetch_all(db)
    .await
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
