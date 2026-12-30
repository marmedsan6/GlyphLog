//! Descargar los datos y borrar la cuenta (RF-7 y RF-9 de SPEC-app-movil.md).

use std::sync::Arc;

use sqlx::{Connection, PgPool};
use uuid::Uuid;

use crate::{
    account_data_repository::{self, Leftovers},
    auth::{self, JwtVerifier},
    auth_repository, avatar, catalog_queue,
    collection_turn::Turn,
    cover,
    error::ApiError,
    external_search::ExternalSearchService,
    simkl_service::Simkl,
};

const USER_MISSING: ApiError = ApiError::Missing("Usuario no encontrado");
/// La API tiene que tener la respuesta entera en memoria, y al recibirla llega a ocupar
/// tres veces su tamaño.
const MAX_EXPORT_BYTES: i32 = 60_000_000;
const TOO_BIG: &str = "Tus datos superan el tamaño máximo de una descarga (60 MB). Borra \
                       conversaciones o acorta notas y vuelve a intentarlo.";

/// La consulta va en su propia tarea, que se queda con el turno y la conexión hasta recibirla.
/// Si el navegador corta, SQLx lee igualmente la respuesta entera antes de reutilizar la
/// conexión: sin esto el turno quedaría libre con esa memoria todavía ocupada.
pub(crate) async fn export(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    turn: Turn,
) -> Result<(String, Turn), ApiError> {
    let mut db = pool.acquire().await?;
    let user = auth::authenticate_jwt(&mut db, jwt, token).await?;
    let (data, turn) = tokio::spawn(async move {
        let data = account_data_repository::export(&mut db, user, MAX_EXPORT_BYTES).await;
        // La conexión vuelve al pool con el búfer del tamaño de la respuesta: con decenas de
        // MB en cada una de las 15, la memoria se queda ocupada.
        db.shrink_buffers();
        (data, turn)
    })
    .await
    .map_err(|_| ApiError::Internal)?;
    let data = data?
        .ok_or(USER_MISSING)?
        .ok_or_else(|| ApiError::Invalid(TOO_BIG.into()))?;
    Ok((data, turn))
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
    catalog: &ExternalSearchService,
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
    catalog_queue::forget(catalog, user);

    // En su propia tarea: si el navegador corta la conexión, la limpieza termina igual.
    tokio::spawn(clean_up(user, left, simkl))
        .await
        .map_err(|_| ApiError::Internal)
}

async fn clean_up(user: Uuid, left: Leftovers, simkl: Option<Arc<Simkl>>) {
    if let Some(avatar) = left.avatar
        && avatar::remove(&avatar).await.is_err()
    {
        eprintln!("Avatar sin borrar de una cuenta eliminada: {avatar:?}");
    }
    for url in left.covers {
        if cover::remove(&url).await.is_err() {
            eprintln!("Portada sin borrar de una cuenta eliminada: {url:?}");
        }
    }
    if let Some(simkl) = simkl {
        simkl.revoke(user, left.simkl_tokens).await;
    }
}
