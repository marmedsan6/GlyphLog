//! Descargar los datos y borrar la cuenta (RF-7 y RF-9 de SPEC-app-movil.md).

use std::sync::Arc;

use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    account_data_repository::{self, Leftovers},
    auth::{self, JwtVerifier},
    auth_repository, avatar, cover,
    error::ApiError,
    simkl_service::Simkl,
};

const USER_MISSING: ApiError = ApiError::Missing("Usuario no encontrado");

pub(crate) async fn export(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
) -> Result<String, ApiError> {
    let mut db = pool.acquire().await?;
    let user = auth::authenticate_jwt(&mut db, jwt, token).await?;
    account_data_repository::export(&mut db, user)
        .await?
        .ok_or(USER_MISSING)
}

/// Borra la cuenta y todo lo que cuelga de ella.
///
/// Primero se confirma en la base de datos y después se limpia fuera. Al revés, un
/// fallo a medias dejaría una cuenta viva sin sus portadas. Si lo que falla es la
/// limpieza, la cuenta ya no existe y el archivo queda anotado en el registro (EC-5).
pub(crate) async fn delete(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    confirmed: Result<(), ApiError>,
    simkl: Option<Arc<Simkl>>,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let user = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    confirmed?;
    // Con la fila bloqueada nadie añade entradas ni portadas mientras se hace la lista.
    auth_repository::lock_user(&mut tx, user).await?;
    let mut left = account_data_repository::leftovers(&mut tx, user).await?;
    account_data_repository::delete(&mut tx, user).await?;
    // La portada de una entrada es texto libre: alguien podría apuntar a la de otra
    // persona y borrar su propia cuenta para eliminarla.
    let in_use = account_data_repository::covers_in_use(&mut tx, &left.covers).await?;
    left.covers.retain(|cover| !in_use.contains(cover));
    tx.commit().await?;

    // En su propia tarea: si el navegador corta la conexión, la limpieza termina igual.
    tokio::spawn(clean_up(user, left, simkl))
        .await
        .map_err(|_| ApiError::Internal)
}

async fn clean_up(user: Uuid, left: Leftovers, simkl: Option<Arc<Simkl>>) {
    if let Some(avatar) = left.avatar
        && avatar::remove(&avatar).await.is_err()
    {
        eprintln!("Avatar sin borrar de una cuenta eliminada: {avatar}");
    }
    for url in left.covers {
        if cover::remove(&url).await.is_err() {
            eprintln!("Portada sin borrar de una cuenta eliminada: {url}");
        }
    }
    if let Some(simkl) = simkl {
        simkl.revoke(user, left.simkl_tokens).await;
    }
}
