//! Admisión de los cuerpos grandes: sesión antes de leerlos y un presupuesto de memoria común.
//!
//! La API tiene 768 MiB. Sin esto, unas decenas de peticiones de 12 MB a la vez, aunque sean
//! anónimas, se guardan enteras en memoria antes de que nadie mire quién las manda.

use std::{
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll},
    time::Duration,
};

use axum::{
    body::{Body, Bytes, HttpBody},
    extract::{FromRequest, Request},
    http::HeaderMap,
    middleware::Next,
    response::{IntoResponse, Response},
};
use futures_util::StreamExt;
use http_body::{Frame, SizeHint};
use tokio::sync::OwnedSemaphorePermit;

use super::AppState;
use crate::{
    auth::{bearer_token, lookup_owner},
    collection_turn::BUSY,
    entry_form::MAX_BODY_SIZE,
    error::ApiError,
};

/// Bytes de cuerpos grandes que se atienden a la vez, en KiB. Al leer un formulario puede
/// haber varias copias, así que la memoria real es unas tres veces mayor.
pub(super) const BUDGET_KIB: usize = 48 * 1024;
/// Lo mínimo que cuenta una petición: también limita cuántas pequeñas entran a la vez.
const MIN_COST_KIB: usize = 64;
const WAIT: Duration = Duration::from_secs(30);
const DRAIN_WAIT: Duration = Duration::from_secs(10);

/// Un cuerpo admitido. El turno se devuelve al soltarlo, así que quien lo recibe lo guarda
/// hasta que responde.
pub(super) struct Admitted<T> {
    pub(super) body: T,
    pub(super) permit: Option<OwnedSemaphorePermit>,
}

impl<T: FromRequest<AppState>> FromRequest<AppState> for Admitted<T> {
    type Rejection = Response;

    async fn from_request(request: Request, state: &AppState) -> Result<Self, Response> {
        let size = request.body().size_hint();
        let mut permit = None;
        if size.exact() != Some(0) {
            // Sin `Content-Length` se cuenta lo máximo que la ruta podría leer.
            let bytes = size.upper().map_or(MAX_BODY_SIZE, |bytes| {
                usize::try_from(bytes).map_or(MAX_BODY_SIZE, |bytes| bytes.min(MAX_BODY_SIZE))
            });
            let cost = bytes.div_ceil(1024).max(MIN_COST_KIB);
            match admit(
                request.headers().clone(),
                state,
                u32::try_from(cost).unwrap_or(u32::MAX),
            )
            .await
            {
                Ok(admitted) => permit = Some(admitted),
                Err(error) => return Err(error.into_response()),
            }
        }
        let body = T::from_request(request, state)
            .await
            .map_err(IntoResponse::into_response)?;
        Ok(Self { body, permit })
    }
}

async fn admit(
    headers: HeaderMap,
    state: &AppState,
    cost: u32,
) -> Result<OwnedSemaphorePermit, ApiError> {
    let token = bearer_token(&headers)?;
    {
        // Solo consulta: la ruta vuelve a autenticar y aplica sus permisos.
        let mut db = state.pool.acquire().await?;
        lookup_owner(&mut db, &state.jwt, token, false).await?;
    }
    tokio::time::timeout(WAIT, state.body_budget.clone().acquire_many_owned(cost))
        .await
        .map_err(|_| ApiError::Unavailable(BUSY))?
        .map_err(|_| ApiError::Internal)
}

/// Antes de responder, descarta sin guardarlo lo que nadie haya leído del cuerpo: un 401, un
/// 413 o cualquier rechazo temprano. nginx ya lo tiene entero y lo está enviando; si la API
/// cerrase sin leerlo, el corte le llegaría antes que la respuesta y devolvería un 502.
pub(super) async fn drain_unread(request: Request, next: Next) -> Response {
    let unread = Arc::new(Mutex::new(None));
    let (parts, body) = request.into_parts();
    let body = Body::new(Returned {
        body: Some(body),
        unread: unread.clone(),
    });
    let response = next.run(Request::from_parts(parts, body)).await;
    let left = unread.lock().ok().and_then(|mut body| body.take());
    if let Some(body) = left {
        let mut body = Body::into_data_stream(body);
        let _ = tokio::time::timeout(DRAIN_WAIT, async {
            let mut read = 0;
            while let Some(Ok(chunk)) = body.next().await {
                read += chunk.len();
                if read > MAX_BODY_SIZE {
                    break;
                }
            }
        })
        .await;
    }
    response
}

/// Un cuerpo que, si se suelta a medio leer, vuelve a quien lo entregó.
struct Returned {
    body: Option<Body>,
    unread: Arc<Mutex<Option<Body>>>,
}

impl HttpBody for Returned {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        match self.body.as_mut() {
            Some(body) => Pin::new(body).poll_frame(context),
            None => Poll::Ready(None),
        }
    }

    fn is_end_stream(&self) -> bool {
        self.body.as_ref().is_none_or(HttpBody::is_end_stream)
    }

    fn size_hint(&self) -> SizeHint {
        self.body
            .as_ref()
            .map_or_else(SizeHint::default, HttpBody::size_hint)
    }
}

impl Drop for Returned {
    fn drop(&mut self) {
        if let Some(body) = self.body.take().filter(|body| !body.is_end_stream())
            && let Ok(mut unread) = self.unread.lock()
        {
            *unread = Some(body);
        }
    }
}
