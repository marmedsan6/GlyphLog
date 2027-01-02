//! Las reservas de envío y los enlaces se escriben en la misma transacción.
use crate::{auth_repository, error::ApiError};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// Gmail admite unos 500 correos al día.
const DAILY_TOTAL: i64 = 400;
/// Confirmar no pide captcha: no puede gastar lo que necesita quien ha perdido el acceso.
const DAILY_CONFIRMATIONS: i64 = 300;
const HOURLY_PER_ACCOUNT: i64 = 3;

pub(crate) async fn reserve(
    pool: &PgPool,
    user: Uuid,
    purpose: &str,
    hash: &[u8],
) -> Result<String, ApiError> {
    let mut tx = pool.begin().await?;
    auth_repository::lock_user(&mut tx, user).await?;
    let (email, verified, password): (String, bool, bool) = sqlx::query_as(
        "SELECT email,email_verified,hashed_password IS NOT NULL FROM users WHERE id=$1",
    )
    .bind(user)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ApiError::NotFound)?;
    if purpose == "confirm" && verified {
        return Err(ApiError::Conflict("El correo ya está confirmado"));
    }
    if purpose == "recover" && !password {
        return Err(ApiError::NotFound);
    }
    // Una sola cuota para todas las réplicas. Nunca se espera al SMTP bajo este bloqueo.
    sqlx::query("SELECT pg_advisory_xact_lock(123014)")
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "DELETE FROM account_mail_sends WHERE sent_at <= clock_timestamp() - interval '24 hours'",
    )
    .execute(&mut *tx)
    .await?;
    let (total, confirmations, hour, day): (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*),
                count(*) FILTER (WHERE purpose = 'confirm'),
                count(*) FILTER (WHERE user_id = $1 AND purpose = $2
                                 AND sent_at > clock_timestamp() - interval '1 hour'),
                count(*) FILTER (WHERE user_id = $1 AND purpose = $2)
         FROM account_mail_sends",
    )
    .bind(user)
    .bind(purpose)
    .fetch_one(&mut *tx)
    .await?;
    let confirm = purpose == "confirm";
    let daily = if confirm { 5 } else { 10 };
    if total >= DAILY_TOTAL
        || (confirm && confirmations >= DAILY_CONFIRMATIONS)
        || hour >= HOURLY_PER_ACCOUNT
        || day >= daily
    {
        return Err(ApiError::RateLimited(3600));
    }
    sqlx::query("INSERT INTO account_mail_sends(user_id, purpose) VALUES ($1, $2)")
        .bind(user)
        .bind(purpose)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO account_mail_tokens(user_id,purpose,token_hash,expires_at)
      VALUES ($1,$2,$3,clock_timestamp()+CASE WHEN $2='recover' THEN interval '1 hour' ELSE interval '24 hours' END)
      ON CONFLICT(user_id,purpose) DO UPDATE SET token_hash=excluded.token_hash,expires_at=excluded.expires_at")
      .bind(user).bind(purpose).bind(hash).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(email)
}

pub(crate) async fn owner(pool: &PgPool, purpose: &str, hash: &[u8]) -> Result<Uuid, ApiError> {
    sqlx::query_scalar("SELECT user_id FROM account_mail_tokens WHERE token_hash=$1 AND purpose=$2 AND expires_at>clock_timestamp()")
    .bind(hash).bind(purpose).fetch_optional(pool).await?.ok_or(ApiError::LinkInvalid)
}

pub(crate) async fn consume(
    db: &mut PgConnection,
    user: Uuid,
    purpose: &str,
    hash: &[u8],
) -> Result<(), ApiError> {
    auth_repository::lock_user(db, user).await?;
    let deleted=sqlx::query("DELETE FROM account_mail_tokens WHERE user_id=$1 AND purpose=$2 AND token_hash=$3 AND expires_at>clock_timestamp()")
    .bind(user).bind(purpose).bind(hash).execute(&mut *db).await?;
    if deleted.rows_affected() != 1 {
        return Err(ApiError::LinkInvalid);
    }
    sqlx::query("UPDATE users SET email_verified=true WHERE id=$1")
        .bind(user)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn invalidate(
    db: &mut PgConnection,
    user: Uuid,
    purpose: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM account_mail_tokens WHERE user_id=$1 AND purpose=$2")
        .bind(user)
        .bind(purpose)
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn reset(
    db: &mut PgConnection,
    user: Uuid,
    password: &str,
) -> Result<String, ApiError> {
    let email = sqlx::query_scalar(
        "UPDATE users SET hashed_password=$2,recovery_code_hash=NULL,provider_id=NULL,updated_at=now()
      WHERE id=$1 AND hashed_password IS NOT NULL AND provider='local' RETURNING email",
    )
    .bind(user)
    .bind(password)
    .fetch_optional(&mut *db)
    .await?
    .ok_or(ApiError::LinkInvalid)?;
    invalidate(db, user, "confirm").await?;
    Ok(email)
}
