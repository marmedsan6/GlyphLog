//! Cambio de contraseña con la sesión abierta. Cierra las demás sesiones y revoca
//! dispositivos y asistentes (RF-6): si alguien más tenía acceso, lo pierde en ese momento.
//! Recuperarla sin sesión va por correo (`mail_service.rs`, ADR-046).

use sqlx::PgPool;

use crate::{
    account_input::PasswordChange,
    account_service::{hash_password, verify_password},
    auth::{self, JwtVerifier},
    auth_repository, device_repository,
    error::ApiError,
    mail_repository, session_repository,
};

/// 400 y no 401: la sesión es válida, y la web trataría un 401 como sesión caducada.
const WRONG_PASSWORD: ApiError = ApiError::BadRequest("La contraseña actual no es correcta");
const NO_PASSWORD: ApiError = ApiError::Conflict("Tu cuenta entra con Google: no tiene contraseña");

/// Solo sigue viva la sesión que lo pide.
pub(crate) async fn change_password(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    request: Result<PasswordChange, ApiError>,
) -> Result<(), ApiError> {
    let session = auth::authenticate_session(&mut *pool.acquire().await?, jwt, token).await?;
    let request = request?;
    let user = session.user_id;
    let current = auth_repository::password_hash(pool, user)
        .await?
        .ok_or(NO_PASSWORD)?;
    if !verify_password(request.current_password, current.clone()).await? {
        return Err(WRONG_PASSWORD);
    }
    let password = hash_password(request.new_password).await?;

    let mut tx = pool.begin().await?;
    auth_repository::lock_user(&mut tx, user).await?;
    if !auth_repository::replace_password(&mut tx, user, &current, &password).await? {
        return Err(WRONG_PASSWORD);
    }
    mail_repository::invalidate(&mut tx, user, "recover").await?;
    session_repository::revoke_all(&mut tx, user, session.session_id).await?;
    device_repository::revoke_all(&mut tx, user).await?;
    tx.commit().await?;
    Ok(())
}
