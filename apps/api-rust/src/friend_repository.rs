use crate::{
    community::{ActivityVisibility, PublicWork},
    entry_repository::EntryType,
};
use sqlx::PgConnection;
use uuid::Uuid;

pub(crate) async fn lookup(db: &mut PgConnection, name: &str) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT id FROM users WHERE lower(username) = lower($1)")
        .bind(name)
        .fetch_optional(db)
        .await
}

/// Bloquear, solicitar, aceptar y denunciar toman las cuentas en el mismo orden. Las
/// comprobaciones van en otra consulta para ver también lo confirmado durante la espera.
pub(crate) async fn lock_pair(
    db: &mut PgConnection,
    user: Uuid,
    other: Uuid,
) -> sqlx::Result<bool> {
    Ok(
        sqlx::query("SELECT id FROM users WHERE id IN ($1, $2) ORDER BY id FOR UPDATE")
            .bind(user)
            .bind(other)
            .fetch_all(db)
            .await?
            .len()
            == 2,
    )
}

#[derive(sqlx::FromRow)]
pub(crate) struct Contact {
    pub id: Uuid,
    pub username: String,
    pub avatar_filename: Option<String>,
    pub activity_visibility: ActivityVisibility,
    pub blocked: bool,
    pub incoming: bool,
    pub outgoing: bool,
    pub friends: bool,
}

/// La persona que nos bloqueó es indistinguible de una que no existe.
pub(crate) async fn contact(
    db: &mut PgConnection,
    user: Uuid,
    name: &str,
) -> sqlx::Result<Option<Contact>> {
    sqlx::query_as(
        "SELECT u.id, u.username, u.avatar_filename, u.activity_visibility,
          EXISTS(SELECT 1 FROM blocks WHERE blocker_id = $1 AND blocked_id = u.id) AS blocked,
          f.addressee_id IS NOT DISTINCT FROM $1 AS incoming,
          f.requester_id IS NOT DISTINCT FROM $1 AS outgoing,
          f.accepted_at IS NOT NULL AS friends
         FROM users u LEFT JOIN friendships f ON
             (f.requester_id = $1 AND f.addressee_id = u.id)
             OR (f.addressee_id = $1 AND f.requester_id = u.id)
         WHERE lower(u.username) = lower($2)
           AND NOT EXISTS(SELECT 1 FROM blocks WHERE blocker_id = u.id AND blocked_id = $1)",
    )
    .bind(user)
    .bind(name)
    .fetch_optional(db)
    .await
}

pub(crate) async fn request(db: &mut PgConnection, user: Uuid, other: Uuid) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO friendships(requester_id, addressee_id) VALUES ($1, $2)")
        .bind(user)
        .bind(other)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn accept(db: &mut PgConnection, user: Uuid, other: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE friendships SET accepted_at = clock_timestamp()
         WHERE requester_id = $2 AND addressee_id = $1 AND accepted_at IS NULL",
    )
    .bind(user)
    .bind(other)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn remove(db: &mut PgConnection, user: Uuid, other: Uuid) -> sqlx::Result<bool> {
    Ok(sqlx::query(
        "DELETE FROM friendships WHERE (requester_id = $1 AND addressee_id = $2)
         OR (requester_id = $2 AND addressee_id = $1)",
    )
    .bind(user)
    .bind(other)
    .execute(db)
    .await?
    .rows_affected()
        > 0)
}

pub(crate) async fn block(db: &mut PgConnection, user: Uuid, other: Uuid) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO blocks(blocker_id, blocked_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(user)
    .bind(other)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn unblock(db: &mut PgConnection, user: Uuid, other: Uuid) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM blocks WHERE blocker_id = $1 AND blocked_id = $2")
        .bind(user)
        .bind(other)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn watching(db: &mut PgConnection, user: Uuid) -> sqlx::Result<Vec<PublicWork>> {
    sqlx::query_as(
        "SELECT title, type, cover_image FROM entries
         WHERE user_id = $1 AND status = 'watching'
         ORDER BY updated_at DESC, id LIMIT 10",
    )
    .bind(user)
    .fetch_all(db)
    .await
}

#[derive(sqlx::FromRow)]
pub(crate) struct OverviewRow {
    pub id: Uuid,
    pub username: String,
    pub avatar_filename: Option<String>,
    pub incoming: bool,
    pub friends: bool,
    pub blocked: bool,
    pub common_works: i64,
    pub title: Option<String>,
    pub kind: Option<EntryType>,
}

pub(crate) async fn overview(db: &mut PgConnection, user: Uuid) -> sqlx::Result<Vec<OverviewRow>> {
    sqlx::query_as(
        "WITH contacts AS (
            SELECT CASE WHEN f.requester_id = $1 THEN f.addressee_id ELSE f.requester_id END AS id,
                f.addressee_id = $1 AND f.accepted_at IS NULL AS incoming,
                f.accepted_at IS NOT NULL AS friends, false AS blocked
            FROM friendships f WHERE f.requester_id = $1 OR f.addressee_id = $1
            UNION ALL SELECT blocked_id, false, false, true FROM blocks WHERE blocker_id = $1
         )
         SELECT c.*, u.username, u.avatar_filename, w.title, w.type AS kind,
            CASE WHEN c.incoming THEN (
                SELECT count(*) FROM entries a
                JOIN entries b USING(type, external_source, external_id)
                WHERE a.user_id = $1 AND b.user_id = c.id AND a.external_id IS NOT NULL
            ) ELSE 0 END AS common_works
         FROM contacts c JOIN users u ON u.id = c.id
         LEFT JOIN LATERAL (
            SELECT title, type FROM entries WHERE user_id = c.id AND status = 'watching'
               AND c.friends AND u.activity_visibility <> 'nobody'
            ORDER BY updated_at DESC, id LIMIT 1
         ) w ON true
         WHERE c.blocked OR NOT EXISTS(SELECT 1 FROM blocks b
            WHERE (b.blocker_id = $1 AND b.blocked_id = c.id)
               OR (b.blocker_id = c.id AND b.blocked_id = $1))
         ORDER BY lower(u.username)",
    )
    .bind(user)
    .fetch_all(db)
    .await
}
