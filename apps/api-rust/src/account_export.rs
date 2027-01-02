//! La descarga de todos los datos de una cuenta, escrita a medida que se lee (RF-7).
//!
//! PostgreSQL manda fila a fila y aquí solo se junta el JSON en trozos pequeños, así que la
//! memoria no depende del tamaño de la cuenta. Todo sale de una transacción REPEATABLE READ:
//! aunque tarde, es la copia de un mismo instante.

use std::{io, time::Duration};

use axum::body::{Body, Bytes};
use futures_util::{Stream, TryStreamExt, stream};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use tokio::{sync::mpsc, task::JoinHandle};
use uuid::Uuid;

use crate::{
    account_data_repository::{self, ExportHeader, NestedRow},
    auth::{self, JwtVerifier},
    collection_turn::Turn,
    error::ApiError,
    list_repository,
};

const CHUNK: usize = 64 * 1024;
/// nginx guarda la respuesta en disco y lee deprisa. Solo deja de leer si se le llena, con más
/// de 1 GB, y entonces espera a que el navegador se ponga al día.
const STALLED: Duration = Duration::from_secs(10 * 60);
/// Entradas por consulta: PostgreSQL ordena de una vez los avances de todas ellas.
const ENTRIES_PER_QUERY: usize = 100;

pub(crate) async fn start(
    pool: &PgPool,
    jwt: &JwtVerifier,
    token: &str,
    turn: Turn,
) -> Result<Body, ApiError> {
    let mut tx = pool.begin_with(account_data_repository::SNAPSHOT).await?;
    let user = auth::authenticate_jwt(&mut tx, jwt, token).await?;
    // Lo que puede fallar antes de empezar se responde con su código de error.
    let header = account_data_repository::export_header(&mut tx, user)
        .await?
        .ok_or(ApiError::Missing("Usuario no encontrado"))?;
    let (sender, receiver) = mpsc::channel(2);
    let task = tokio::spawn(run(tx, user, header, sender, turn));
    Ok(body(receiver, task))
}

/// Si la tarea falla a medias, el cuerpo acaba en error y la conexión se corta: quien descarga
/// ve un fallo y no un archivo a medias que parece completo.
fn body(receiver: mpsc::Receiver<Bytes>, task: JoinHandle<Result<(), ApiError>>) -> Body {
    Body::from_stream(stream::unfold(Some((receiver, task)), |state| async move {
        let (mut receiver, task) = state?;
        if let Some(chunk) = receiver.recv().await {
            return Some((Ok(chunk), Some((receiver, task))));
        }
        match task.await {
            Ok(Ok(())) => None,
            _ => Some((Err(io::Error::other("Descarga interrumpida")), None)),
        }
    }))
}

/// El turno dura hasta que la conexión queda libre, también si el navegador corta.
async fn run(
    mut tx: Transaction<'static, Postgres>,
    user: Uuid,
    header: ExportHeader,
    sender: mpsc::Sender<Bytes>,
    _turn: Turn,
) -> Result<(), ApiError> {
    let mut out = Writer {
        buffer: Vec::with_capacity(CHUNK),
        sender,
    };
    let result = write(&mut tx, user, header, &mut out).await;
    drop(out);
    let closed = tx.rollback().await;
    result?;
    closed.map_err(Into::into)
}

async fn write(
    db: &mut PgConnection,
    user: Uuid,
    header: ExportHeader,
    out: &mut Writer,
) -> Result<(), ApiError> {
    out.push("{\"exported_at\":").await?;
    out.push(&header.exported_at).await?;
    out.push(",\"account\":").await?;
    out.push(&header.account).await?;

    out.push(",\"entries\":[").await?;
    let entries = account_data_repository::export_entry_ids(db, user).await?;
    for (page, ids) in entries.chunks(ENTRIES_PER_QUERY).enumerate() {
        let rows = account_data_repository::export_entries(db, ids);
        nested(rows, "history", page == 0, out).await?;
    }
    out.push("],\"lists\":[").await?;
    nested(list_repository::export(db, user), "entries", true, out).await?;
    out.push("],\"conversations\":[").await?;
    let conversations = account_data_repository::export_conversation_ids(db, user).await?;
    // De una en una: cada conversación puede ocupar decenas de MB.
    for (page, ids) in conversations.chunks(1).enumerate() {
        let rows = account_data_repository::export_conversations(db, ids);
        nested(rows, "messages", page == 0, out).await?;
    }
    out.push("],\"devices\":[").await?;
    list(account_data_repository::export_devices(db, user), out).await?;
    out.push("],\"sessions\":[").await?;
    list(account_data_repository::export_sessions(db, user), out).await?;
    out.push("],\"ai_usage\":[").await?;
    list(account_data_repository::export_ai_usage(db, user), out).await?;
    out.push("],\"feedback\":[").await?;
    list(account_data_repository::export_feedback(db, user), out).await?;
    out.push("],\"comments\":[").await?;
    list(account_data_repository::export_comments(db, user), out).await?;
    out.push("],\"friends\":[").await?;
    list(account_data_repository::export_friends(db, user), out).await?;
    out.push("],\"blocks\":[").await?;
    list(account_data_repository::export_blocks(db, user), out).await?;
    out.push("],\"reports\":[").await?;
    list(account_data_repository::export_reports(db, user), out).await?;
    out.push("],\"forum_posts\":[").await?;
    list(account_data_repository::export_forum_posts(db, user), out).await?;
    out.push("],\"forum_replies\":[").await?;
    list(account_data_repository::export_forum_replies(db, user), out).await?;
    out.push("],\"forum_votes\":[").await?;
    list(account_data_repository::export_forum_votes(db, user), out).await?;
    out.push("],\"forum_reports\":[").await?;
    list(account_data_repository::export_forum_reports(db, user), out).await?;
    out.push("],\"simkl\":").await?;
    out.push(&header.simkl).await?;
    // Lo último del archivo: la web lo busca para saber que ha llegado entero.
    out.push(",\"complete\":true}").await?;
    out.flush().await
}

async fn list(
    mut rows: impl Stream<Item = sqlx::Result<String>> + Unpin,
    out: &mut Writer,
) -> Result<(), ApiError> {
    let mut first = true;
    while let Some(row) = rows.try_next().await? {
        if !first {
            out.push(",").await?;
        }
        first = false;
        out.push(&row).await?;
    }
    Ok(())
}

/// Cada padre llega seguido de sus hijos, que se escriben dentro de él, en la lista `key`.
async fn nested(
    mut rows: impl Stream<Item = sqlx::Result<NestedRow>> + Unpin,
    key: &str,
    mut first_parent: bool,
    out: &mut Writer,
) -> Result<(), ApiError> {
    let mut open = false;
    let mut first_child = true;
    while let Some(row) = rows.try_next().await? {
        if row.is_parent {
            if open {
                out.push("]}").await?;
            }
            if !first_parent {
                out.push(",").await?;
            }
            let fields = row.data.strip_suffix('}').ok_or(ApiError::Internal)?;
            out.push(fields).await?;
            out.push(",\"").await?;
            out.push(key).await?;
            out.push("\":[").await?;
            (open, first_parent, first_child) = (true, false, true);
        } else {
            if !first_child {
                out.push(",").await?;
            }
            first_child = false;
            out.push(&row.data).await?;
        }
    }
    if open {
        out.push("]}").await?;
    }
    Ok(())
}

struct Writer {
    buffer: Vec<u8>,
    sender: mpsc::Sender<Bytes>,
}

impl Writer {
    async fn push(&mut self, text: &str) -> Result<(), ApiError> {
        self.buffer.extend_from_slice(text.as_bytes());
        if self.buffer.len() >= CHUNK {
            self.flush().await?;
        }
        Ok(())
    }

    /// Falla si el navegador ha cortado o lleva demasiado sin leer.
    async fn flush(&mut self) -> Result<(), ApiError> {
        let chunk = std::mem::replace(&mut self.buffer, Vec::with_capacity(CHUNK));
        tokio::time::timeout(STALLED, self.sender.send(chunk.into()))
            .await
            .map_err(|_| ApiError::Internal)?
            .map_err(|_| ApiError::Internal)
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;

    use super::*;

    async fn received(task: JoinHandle<Result<(), ApiError>>) -> Result<Bytes, axum::Error> {
        let (sender, receiver) = mpsc::channel(2);
        sender.send(Bytes::from_static(b"{\"a\":")).await.unwrap();
        drop(sender);
        to_bytes(body(receiver, task), 1024).await
    }

    #[tokio::test]
    async fn una_descarga_que_falla_a_medias_no_parece_completa() {
        let complete = received(tokio::spawn(async { Ok(()) })).await.unwrap();
        assert_eq!(&complete[..], b"{\"a\":");
        let failed = tokio::spawn(async { Err(ApiError::Internal) });
        assert!(received(failed).await.is_err());
        let panicked = tokio::spawn(async { panic!("fallo de prueba") });
        assert!(received(panicked).await.is_err());
    }
}
