//! Persistencia de conversaciones de GlyphAI sobre el esquema de Alembic.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use sqlx::{FromRow, PgPool, types::Json};
use uuid::Uuid;

use crate::entry_repository::serialize_timestamp;

#[derive(FromRow, Serialize)]
pub(crate) struct Conversation {
    pub(crate) id: Uuid,
    title: String,
    #[serde(serialize_with = "serialize_timestamp")]
    created_at: DateTime<Utc>,
    #[serde(serialize_with = "serialize_timestamp")]
    updated_at: DateTime<Utc>,
}

#[derive(FromRow, Serialize)]
pub(crate) struct Message {
    id: Uuid,
    role: String,
    content: String,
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

pub(crate) async fn messages(db: &PgPool, id: Uuid) -> sqlx::Result<Vec<Message>> {
    sqlx::query_as(
        "SELECT id, role, content, metadata, created_at FROM chat_messages
         WHERE conversation_id = $1 ORDER BY created_at",
    )
    .bind(id)
    .fetch_all(db)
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
