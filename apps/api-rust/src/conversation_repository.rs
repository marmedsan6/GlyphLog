//! Persistencia de conversaciones de GlyphAI sobre el esquema de Alembic.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, PgConnection, PgPool, types::Json};
use uuid::Uuid;

use crate::entry_repository::serialize_timestamp;

#[derive(utoipa::ToSchema, FromRow, Serialize)]
#[schema(as = ConversationListItem)]
pub(crate) struct Conversation {
    pub(crate) id: Uuid,
    title: String,
    #[serde(serialize_with = "serialize_timestamp")]
    created_at: DateTime<Utc>,
    #[serde(serialize_with = "serialize_timestamp")]
    updated_at: DateTime<Utc>,
}

#[derive(utoipa::ToSchema, FromRow, Serialize)]
#[schema(as = ChatMessageResponse)]
pub(crate) struct Message {
    id: Uuid,
    #[schema(value_type = crate::openapi::ChatRole)]
    role: String,
    content: String,
    #[schema(required, value_type = Option<std::collections::BTreeMap<String, Value>>)]
    pub(crate) metadata: Option<Json<Value>>,
    #[serde(serialize_with = "serialize_timestamp")]
    created_at: DateTime<Utc>,
}

pub(crate) async fn create(db: &PgPool, user: Uuid, title: &str) -> sqlx::Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO conversations (id, user_id, title) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(title)
    .fetch_one(db)
    .await
}

pub(crate) async fn find(db: &PgPool, user: Uuid, id: Uuid) -> sqlx::Result<Option<Conversation>> {
    sqlx::query_as(
        "SELECT id, title, created_at, updated_at FROM conversations WHERE id = $1 AND user_id = $2",
    )
    .bind(id)
    .bind(user)
    .fetch_optional(db)
    .await
}

/// Lo que se devuelve al abrir una conversación: con más, el texto se corta por lo antiguo.
const MAX_SHOWN_MESSAGES: i64 = 500;
const MAX_SHOWN_BYTES: i64 = 2_000_000;

/// Los mensajes más recientes, en orden. El último va siempre, aunque pase él solo del tope.
pub(crate) async fn messages(db: &PgPool, id: Uuid) -> sqlx::Result<Vec<Message>> {
    sqlx::query_as(
        "SELECT id, role, content, metadata, created_at FROM chat_messages
         WHERE id IN (
            SELECT id FROM (
                SELECT id, row_number() OVER recent AS position,
                    sum(octet_length(content) + COALESCE(octet_length(metadata::text), 0))
                        OVER recent AS size
                FROM chat_messages WHERE conversation_id = $1
                WINDOW recent AS (ORDER BY created_at DESC, id DESC)
            ) latest
            WHERE position = 1 OR (position <= $2 AND size <= $3)
         )
         ORDER BY created_at, id",
    )
    .bind(id)
    .bind(MAX_SHOWN_MESSAGES)
    .bind(MAX_SHOWN_BYTES)
    .fetch_all(db)
    .await
}

/// Si la conversación guarda algún mensaje anterior a `first`, el primero que se muestra.
pub(crate) async fn has_older(db: &PgPool, id: Uuid, first: &Message) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM chat_messages
            WHERE conversation_id = $1 AND (created_at, id) < ($2, $3)
         )",
    )
    .bind(id)
    .bind(first.created_at)
    .bind(first.id)
    .fetch_one(db)
    .await
}

pub(crate) async fn add_message(
    db: &PgPool,
    id: Uuid,
    role: &str,
    content: &str,
    metadata: Option<Value>,
) -> sqlx::Result<()> {
    let mut tx = db.begin().await?;
    sqlx::query(
        "INSERT INTO chat_messages (id, conversation_id, role, content, metadata)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(id)
    .bind(role)
    .bind(content)
    // SQLAlchemy JSON distingue JSON null de SQL NULL al escribir None.
    .bind(Json(metadata.unwrap_or(Value::Null)))
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE conversations SET updated_at = now() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

/// Bloquea el mensaje de GlyphAI que contiene la propuesta y devuelve su id y metadatos.
pub(crate) async fn lock_proposal(
    db: &mut PgConnection,
    user: Uuid,
    conversation: Uuid,
    proposal: Uuid,
) -> sqlx::Result<Option<(Uuid, Value)>> {
    // La columna es JSON y convertirla a JSONB falla si algún mensaje contiene «\u0000».
    // Se filtra el id como texto y después se comprueba que sea el de una propuesta.
    let rows: Vec<(Uuid, Json<Value>)> = sqlx::query_as(
        "SELECT m.id, m.metadata FROM chat_messages m
         JOIN conversations c ON c.id = m.conversation_id
         WHERE c.id = $1 AND c.user_id = $2 AND position($3 IN m.metadata::text) > 0
         FOR UPDATE OF m",
    )
    .bind(conversation)
    .bind(user)
    .bind(proposal.to_string())
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, Json(metadata))| (id, metadata))
        .find(|(_, metadata)| {
            metadata["proposals"]
                .as_array()
                .is_some_and(|items| items.iter().any(|item| item["id"] == proposal.to_string()))
        }))
}

pub(crate) async fn set_metadata(
    db: &mut PgConnection,
    message: Uuid,
    metadata: Value,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE chat_messages SET metadata = $2 WHERE id = $1")
        .bind(message)
        .bind(Json(metadata))
        .execute(db)
        .await?;
    Ok(())
}

pub(crate) async fn list(
    db: &PgPool,
    user: Uuid,
    offset: i64,
    limit: i64,
) -> sqlx::Result<(Vec<Conversation>, i64)> {
    const FILTER: &str = "FROM conversations c WHERE c.user_id = $1
                          AND EXISTS (SELECT 1 FROM chat_messages m WHERE m.conversation_id = c.id)";
    let mut tx = db.begin().await?;
    let items = sqlx::query_as(&format!(
        "SELECT id, title, created_at, updated_at {FILTER} ORDER BY updated_at DESC LIMIT $2 OFFSET $3"
    ))
    .bind(user)
    .bind(limit)
    .bind(offset)
    .fetch_all(&mut *tx)
    .await?;
    let total = sqlx::query_scalar(&format!("SELECT count(*) {FILTER}"))
        .bind(user)
        .fetch_one(&mut *tx)
        .await?;
    tx.rollback().await?;
    Ok((items, total))
}

pub(crate) async fn delete(db: &PgPool, user: Uuid, id: Uuid) -> sqlx::Result<bool> {
    let deleted = sqlx::query("DELETE FROM conversations WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user)
        .execute(db)
        .await?;
    Ok(deleted.rows_affected() != 0)
}
