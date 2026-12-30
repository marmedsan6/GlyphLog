//! Turnos para las lecturas que cargan una colección o un historial entero.
//!
//! Con el máximo de entradas y los campos al límite, una colección ocupa decenas de MB en
//! memoria. Sin turno, unas decenas de peticiones a la vez,
//! aunque sean de una sola cuenta, agotan los 768 MiB de la API. El turno es común a todas
//! las cuentas porque la memoria también lo es.

use std::{convert::Infallible, time::Duration};

use axum::body::{Body, Bytes};
use futures_util::stream;
use tokio::sync::{Semaphore, SemaphorePermit};

use crate::error::ApiError;

static READS: Semaphore = Semaphore::const_new(2);
/// La descarga de datos ocupa poca memoria, pero retiene una conexión de las 15 y hace trabajar
/// a PostgreSQL mientras dura. Aparte, para que una larga no frene la portada de los demás.
static EXPORTS: Semaphore = Semaphore::const_new(2);
/// Simkl tiene turno propio: compara la biblioteca mientras consulta a otros servicios, que
/// pueden tardar medio minuto, y con el de arriba dejaría esperando a la portada de todos.
static SIMKL: Semaphore = Semaphore::const_new(1);
const WAIT: Duration = Duration::from_secs(30);
pub(crate) const BUSY: &str = "El servidor está ocupado. Inténtalo de nuevo en unos segundos.";

/// Se devuelve al soltarlo.
pub(crate) type Turn = SemaphorePermit<'static>;

pub(crate) async fn take(semaphore: &'static Semaphore) -> Result<Turn, ApiError> {
    tokio::time::timeout(WAIT, semaphore.acquire())
        .await
        .map_err(|_| ApiError::Unavailable(BUSY))?
        .map_err(|_| ApiError::Internal)
}

pub(crate) async fn read() -> Result<Turn, ApiError> {
    take(&READS).await
}

pub(crate) async fn export() -> Result<Turn, ApiError> {
    take(&EXPORTS).await
}

pub(crate) async fn simkl() -> Result<Turn, ApiError> {
    take(&SIMKL).await
}

/// Envía `data` a trozos y no devuelve el turno hasta el último: mientras tanto sigue entera
/// en memoria.
pub(crate) fn send_holding(data: impl Into<Bytes>, turn: Turn) -> Body {
    let state = (data.into(), turn);
    Body::from_stream(stream::unfold(state, |(mut left, turn)| async move {
        if left.is_empty() {
            return None;
        }
        let chunk = left.split_to(left.len().min(64 * 1024));
        Some((Ok::<_, Infallible>(chunk), (left, turn)))
    }))
}
