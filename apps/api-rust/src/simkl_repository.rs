use crate::{
    entry_repository::{
        EntryType, ExternalRef, ExternalSource, collection_full, has_duplicate, has_room,
    },
    error::ApiError,
    session_repository,
    simkl_service::*,
    works_repository,
};
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;
type Result<T> = std::result::Result<T, ApiError>;

/// Entradas `e` que se copian a Simkl: las que tienen la obra de su catálogo.
const LINKED: &str = "(e.type='anime' AND e.external_source='anilist'
    OR e.type IN ('series','movie') AND e.external_source='trakt')";
/// La entrada `e` no está como la última vez que se envió.
const CHANGED: &str = "(e.status,coalesce(e.current_progress::int,0),e.rating::float8)
    IS DISTINCT FROM (s.status,coalesce(s.progress,0),s.rating)";

pub(crate) async fn status(pool: &PgPool, user: Uuid) -> Result<Option<SimklStatus>> {
    // Tampoco ha llegado lo que lleva un rato esperando, como los episodios que Trakt no tiene.
    Ok(sqlx::query_as(&format!(
        "SELECT true available, true connected, can_write, send_changes, needs_reconnect, connected_at, last_import_at,
            (SELECT count(*) FROM simkl_synced_entries s JOIN entries e ON e.id=s.entry_id
              WHERE s.user_id=c.user_id AND (s.unsent
                OR {LINKED} AND e.external_id=s.external_id AND {CHANGED}
                  AND e.updated_at<=now()-interval '10 minutes')) unsent
          FROM simkl_connections c
          WHERE user_id=$1",
    ))
    .bind(user)
    .fetch_optional(pool)
    .await?)
}

pub(crate) async fn authorize(
    pool: &PgPool,
    user: Uuid,
    hash: &[u8],
    verifier: Vec<u8>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO simkl_authorizations(user_id, state_hash, verifier)
          VALUES($1, $2, $3)
          ON CONFLICT(user_id)
          DO UPDATE SET state_hash=excluded.state_hash, verifier=excluded.verifier, expires_at=excluded.expires_at",
    )
    .bind(user)
    .bind(hash)
    .bind(verifier)
    .execute(pool)
    .await?;
    Ok(())
}

pub(crate) async fn consume(pool: &PgPool, user: Uuid, hash: &[u8]) -> Result<Option<Vec<u8>>> {
    Ok(sqlx::query_scalar(
        "DELETE
          FROM simkl_authorizations
          WHERE user_id=$1 AND state_hash=$2 AND expires_at>now()
          RETURNING verifier",
    )
    .bind(user)
    .bind(hash)
    .fetch_optional(pool)
    .await?)
}

pub(crate) async fn replace(
    pool: &PgPool,
    user: Uuid,
    new: Option<(Vec<u8>, i32, bool)>,
) -> Result<Option<Vec<u8>>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT id FROM users WHERE id=$1 FOR UPDATE")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    let old = sqlx::query_scalar("DELETE FROM simkl_connections WHERE user_id=$1 RETURNING tokens")
        .bind(user)
        .fetch_optional(&mut *tx)
        .await?;
    if let Some((tokens, ttl, write)) = new {
        sqlx::query(
            "INSERT INTO simkl_connections(user_id, grant_id, tokens, expires_at, can_write)
          VALUES($1, $2, $3, now()+make_interval(secs=>$4::int), $5)",
        )
        .bind(user)
        .bind(Uuid::new_v4())
        .bind(tokens)
        .bind(ttl)
        .bind(write)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query("DELETE FROM simkl_authorizations WHERE user_id=$1")
            .bind(user)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(old)
}

pub(crate) async fn locked_tokens(
    db: &mut PgConnection,
    user: Uuid,
    grant: Uuid,
    write: bool,
) -> Result<Option<(Vec<u8>, bool)>> {
    Ok(sqlx::query_as(
        "SELECT tokens, expires_at<=now()+interval '1 day'
          FROM simkl_connections
          WHERE user_id=$1
          AND grant_id=$2
          AND NOT needs_reconnect AND (NOT $3 OR send_changes) FOR UPDATE",
    )
    .bind(user)
    .bind(grant)
    .bind(write)
    .fetch_optional(db)
    .await?)
}

pub(crate) async fn refresh(
    db: &mut PgConnection,
    user: Uuid,
    tokens: Vec<u8>,
    ttl: i32,
    write: Option<bool>,
) -> Result<()> {
    sqlx::query(
        "UPDATE simkl_connections
          SET tokens=$2, expires_at=now()+make_interval(secs=>$3::int), can_write=coalesce($4, can_write),
          send_changes=send_changes AND coalesce($4, can_write)
          WHERE user_id=$1",
    )
    .bind(user)
    .bind(tokens)
    .bind(ttl)
    .bind(write)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn reject(db: &mut PgConnection, user: Uuid) -> Result<()> {
    sqlx::query("UPDATE simkl_connections SET needs_reconnect=true WHERE user_id=$1")
        .bind(user)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn readonly(pool: &PgPool, user: Uuid, grant: Uuid) -> Result<()> {
    sqlx::query(
        "UPDATE simkl_connections SET can_write=false, send_changes=false
          WHERE user_id=$1
          AND grant_id=$2",
    )
    .bind(user)
    .bind(grant)
    .execute(pool)
    .await?;
    Ok(())
}

pub(crate) async fn configure(pool: &PgPool, user: Uuid, enable: bool) -> Result<()> {
    let mut tx = pool.begin().await?;
    // La cascada puede borrar entradas antes que la conexión. Las marcas referencian ambas.
    session_repository::hold_user(&mut tx, user).await?;
    let old: bool = sqlx::query_scalar(
        "SELECT send_changes
          FROM simkl_connections
          WHERE user_id=$1
          AND NOT needs_reconnect AND (NOT $2 OR can_write) FOR UPDATE",
    )
    .bind(user)
    .bind(enable)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::Conflict(
        "Conecta Simkl con los permisos necesarios.",
    ))?;
    if old != enable {
        sqlx::query("UPDATE simkl_connections SET send_changes=$2 WHERE user_id=$1")
            .bind(user)
            .bind(enable)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM simkl_synced_entries WHERE user_id=$1")
            .bind(user)
            .execute(&mut *tx)
            .await?;
        if enable {
            sqlx::query(&format!(
        "INSERT INTO simkl_synced_entries SELECT id, user_id, external_id, status, current_progress::int, rating::float8
          FROM entries e
          WHERE user_id=$1 AND {LINKED}",
    ))
    .bind(user)
    .execute(&mut *tx)
    .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn snapshot(pool: &PgPool, user: Uuid) -> Result<Option<(Uuid, Option<Value>)>> {
    Ok(sqlx::query_as(
        "SELECT grant_id, activities
          FROM simkl_connections
          WHERE user_id=$1
          AND NOT needs_reconnect",
    )
    .bind(user)
    .fetch_optional(pool)
    .await?)
}

pub(crate) async fn save_preview(
    pool: &PgPool,
    user: Uuid,
    grant: Uuid,
    prior: Option<Value>,
    preview: Value,
) -> Result<()> {
    if sqlx::query(
        "UPDATE simkl_connections
          SET preview=$3, preview_at=clock_timestamp()
          WHERE user_id=$1
          AND grant_id=$2 AND activities IS NOT DISTINCT FROM $4",
    )
    .bind(user)
    .bind(grant)
    .bind(preview)
    .bind(prior)
    .execute(pool)
    .await?
    .rows_affected()
        == 0
    {
        return Err(ApiError::Conflict(
            "La conexión o la lista ha cambiado. Repite la vista previa.",
        ));
    }
    Ok(())
}

pub(crate) async fn lock_preview(
    db: &mut PgConnection,
    user: Uuid,
) -> Result<Option<(Value, bool)>> {
    // La importación bloquea la conexión y las entradas antes de insertar avances o altas.
    if !session_repository::hold_user(db, user).await? {
        return Ok(None);
    }
    Ok(sqlx::query_as(
        "SELECT preview, send_changes
          FROM simkl_connections
          WHERE user_id=$1 AND preview_at>now()-interval '1 hour'
          AND NOT needs_reconnect FOR UPDATE",
    )
    .bind(user)
    .fetch_optional(db)
    .await?)
}

pub(crate) async fn finish(db: &mut PgConnection, user: Uuid, activities: Value) -> Result<()> {
    sqlx::query(
        "UPDATE simkl_connections
          SET activities=$2, last_import_at=clock_timestamp(), preview=NULL, preview_at=NULL
          WHERE user_id=$1",
    )
    .bind(user)
    .bind(activities)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn entries(db: &mut PgConnection, user: Uuid, lock: bool) -> Result<Vec<Local>> {
    let suffix = if lock { " FOR UPDATE OF e" } else { "" };
    Ok(sqlx::query_as(&format!(
        "SELECT e.id, e.type, e.external_id, w.data->>'imdb_id' imdb_id, e.title, e.year, e.status,
             e.current_progress::int progress, e.progress_total::int total, e.rating::float8 rating
        FROM entries e LEFT JOIN works w ON w.external_id=e.external_id
          AND w.source=CASE e.type WHEN 'series' THEN 'trakt_show' WHEN 'movie' THEN 'trakt_film' END
        WHERE e.user_id=$1
          AND ({LINKED} OR e.type IN ('anime','series','movie') AND e.external_id IS NULL)
        ORDER BY e.id{suffix}"
    ))
    .bind(user)
    .fetch_all(db)
    .await?)
}

/// Vacío si mientras tanto apareció otra entrada de la misma obra, que es única.
pub(crate) async fn create(
    db: &mut PgConnection,
    user: Uuid,
    c: &Candidate,
) -> Result<Option<Uuid>> {
    let i = &c.item;
    let work = ExternalRef {
        source: ExternalSource::for_type(i.r#type),
        id: i.external_id.clone(),
    };
    // Una escrita a mano con el mismo título no choca en el índice de obras.
    if has_duplicate(db, user, None, i.r#type, &i.title, i.year, Some(&work)).await? {
        return Ok(None);
    }
    // La importación es una sola transacción: si no cabe todo, no se guarda nada.
    if !has_room(db, user).await? {
        return Err(ApiError::Invalid(collection_full()));
    }
    let created = sqlx::query_scalar(
        "INSERT INTO entries(id, user_id, title, type, status, current_progress, progress_unit, rating, year, cover_image, genres, season, release_status, progress_total, external_id, external_source)
          VALUES($1, $2, $3, $14, $4, $5::int, $15, $6::float8, $7, $8, $9, $10, $11, $12::int, $13, $16)
          ON CONFLICT DO NOTHING RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(&i.title)
    .bind(i.state.status)
    .bind(i.state.progress)
    .bind(i.state.rating)
    // El resto de la aplicación no admite años anteriores a 1950.
    .bind(i.year.filter(|year| (1950..=2100).contains(year)))
    .bind(&c.cover)
    .bind(sqlx::types::Json(&c.genres))
    .bind(&c.season)
    .bind(c.release)
    .bind(c.total)
    .bind(&i.external_id)
    .bind(i.r#type)
    .bind(i.r#type.fixed_unit())
    .bind(work.source.as_str())
    .fetch_optional(&mut *db)
    .await?;
    // El total de una serie lo mandan sus temporadas: si ya se conocen, desde el principio.
    if let Some(id) = created
        && work.source == ExternalSource::Trakt
        && let Some(known) =
            works_repository::find(&mut *db, work.source.into(), i.r#type, &work.id).await?
        && known.work.url.is_some()
    {
        works_repository::link(db, id, work.source, &work.id, &known.work).await?;
    }
    Ok(created)
}

pub(crate) async fn update(
    db: &mut PgConnection,
    user: Uuid,
    id: Uuid,
    s: SimklState,
) -> Result<()> {
    let e = crate::entry_repository::lock_owned(db, id, user)
        .await?
        .ok_or(ApiError::NotFound)?;
    let next = s.progress.unwrap_or_default().into();
    if e.current_progress.unwrap_or_default() != next {
        crate::entry_repository::record_progress(
            db,
            &e,
            e.r#type.fixed_unit(),
            None,
            next,
            "simkl",
        )
        .await?;
    }
    sqlx::query(
        "UPDATE entries SET status=$2, current_progress=$3::int, rating=$4::float8, updated_at=clock_timestamp()
          WHERE id=$1",
    )
    .bind(id)
    .bind(s.status)
    .bind(s.progress)
    .bind(s.rating)
    .execute(db)
    .await?;
    Ok(())
}

pub(crate) async fn mark(
    db: &mut PgConnection,
    user: Uuid,
    id: Uuid,
    external: &str,
    s: SimklState,
    unsent: bool,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO simkl_synced_entries SELECT id, user_id, $3, $4, $5, $6, $7
          FROM entries
          WHERE id=$1 AND user_id=$2
          ON CONFLICT(entry_id)
          DO UPDATE SET external_id=excluded.external_id, status=excluded.status, progress=excluded.progress, rating=excluded.rating, unsent=excluded.unsent",
    )
    .bind(id)
    .bind(user)
    .bind(external)
    .bind(s.status)
    .bind(s.progress)
    .bind(s.rating)
    .bind(unsent)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub(crate) struct Pending {
    pub(crate) id: Uuid,
    pub(crate) r#type: EntryType,
    pub(crate) external_id: String,
    pub(crate) updated_at: DateTime<Utc>,
    #[sqlx(flatten)]
    pub(crate) state: SimklState,
    pub(crate) old_status: Option<crate::entry_repository::EntryStatus>,
    pub(crate) old_progress: Option<i32>,
    pub(crate) old_rating: Option<f64>,
    pub(crate) old_unsent: Option<bool>,
}
impl Pending {
    pub(crate) fn old_state(&self) -> Option<SimklState> {
        Some(SimklState {
            status: self.old_status?,
            progress: self.old_progress,
            rating: self.old_rating,
        })
    }
}

pub(crate) async fn users(pool: &PgPool) -> Result<Vec<(Uuid, Uuid)>> {
    Ok(sqlx::query_as(
        "SELECT user_id, grant_id
          FROM simkl_connections
          WHERE send_changes AND can_write
          AND NOT needs_reconnect",
    )
    .fetch_all(pool)
    .await?)
}

pub(crate) async fn pending(pool: &PgPool, user: Uuid) -> Result<Vec<Pending>> {
    Ok(sqlx::query_as(&format!("SELECT e.id,e.type,e.external_id,e.updated_at,e.status,
            e.current_progress::int progress,e.rating::float8 rating,
            s.status old_status,s.progress old_progress,s.rating old_rating,s.unsent old_unsent
        FROM entries e LEFT JOIN simkl_synced_entries s ON s.entry_id=e.id AND s.external_id=e.external_id
        WHERE e.user_id=$1 AND {LINKED}
          AND e.updated_at<=now()-interval '10 seconds'
          AND {CHANGED}
        ORDER BY e.updated_at,e.id"))
    .bind(user)
    .fetch_all(pool)
    .await?)
}

pub(crate) async fn checkpoint(
    pool: &PgPool,
    user: Uuid,
    grant: Uuid,
    batch: &[(Uuid, &str, SimklState, bool)],
) -> Result<()> {
    let mut tx = pool.begin().await?;
    session_repository::hold_user(&mut tx, user).await?;
    if locked_tokens(&mut tx, user, grant, true).await?.is_some() {
        for &(id, external, state, unsent) in batch {
            mark(&mut tx, user, id, external, state, unsent).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

// El bloqueo de la conexión se libera al renovar. Este otro cubre el lote entero,
// incluso si hay dos procesos de servidor activos durante un despliegue.
pub(crate) async fn claim(db: &mut PgConnection, user: Uuid) -> Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended($1::uuid::text, 4))")
            .bind(user)
            .fetch_one(db)
            .await?,
    )
}
