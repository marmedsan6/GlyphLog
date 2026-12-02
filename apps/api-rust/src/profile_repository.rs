//! Persistencia de los campos de perfil en la tabla de usuarios de Alembic.

use sqlx::PgConnection;
use uuid::Uuid;

#[derive(sqlx::FromRow)]
pub(crate) struct Profile {
    pub(crate) id: Uuid,
    pub(crate) email: String,
    pub(crate) username: Option<String>,
    pub(crate) avatar_filename: Option<String>,
    pub(crate) bio: Option<String>,
}

pub(crate) async fn find(
    db: &mut PgConnection,
    id: Uuid,
    lock: bool,
) -> Result<Option<Profile>, sqlx::Error> {
    let sql = if lock {
        "SELECT id, email, username, avatar_filename, bio FROM users WHERE id = $1 FOR UPDATE"
    } else {
        "SELECT id, email, username, avatar_filename, bio FROM users WHERE id = $1"
    };
    sqlx::query_as(sql).bind(id).fetch_optional(db).await
}

pub(crate) async fn username_matches(
    db: &mut PgConnection,
    username: &str,
) -> Result<usize, sqlx::Error> {
    // ILIKE conserva el comodín '_' de FastAPI. Dos filas bastan para detectar el 500
    // de scalar_one_or_none sin cargar todas las coincidencias en memoria.
    let rows =
        sqlx::query_scalar::<_, Uuid>("SELECT id FROM users WHERE username ILIKE $1 LIMIT 2")
            .bind(username)
            .fetch_all(db)
            .await?;
    Ok(rows.len())
}

pub(crate) async fn update(
    db: &mut PgConnection,
    id: Uuid,
    username: Option<&str>,
    bio: Option<&str>,
) -> Result<Profile, sqlx::Error> {
    sqlx::query_as(
        "UPDATE users SET username = COALESCE($2, username), bio = COALESCE($3, bio),
                          updated_at = now()
         WHERE id = $1 RETURNING id, email, username, avatar_filename, bio",
    )
    .bind(id)
    .bind(username)
    .bind(bio)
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
         WHERE id = $1 RETURNING id, email, username, avatar_filename, bio",
    )
    .bind(id)
    .bind(filename)
    .fetch_one(db)
    .await
}
