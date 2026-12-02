//! Propiedad, título y paginación de las conversaciones.

use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    conversation_repository::{self, Conversation, Message},
    error::ApiError,
    import_input::python_trim,
};

const NOT_FOUND: ApiError = ApiError::Missing("Conversación no encontrada");

#[derive(Serialize)]
pub(crate) struct Page {
    conversations: Vec<Conversation>,
    total: i64,
    page: i64,
    limit: i64,
    total_pages: i64,
}

#[derive(Serialize)]
pub(crate) struct Detail {
    #[serde(flatten)]
    conversation: Conversation,
    messages: Vec<Message>,
}

async fn find(db: &PgPool, user: Uuid, id: Uuid) -> Result<Conversation, ApiError> {
    conversation_repository::find(db, user, id)
        .await?
        .ok_or(NOT_FOUND)
}

pub(crate) async fn resolve(
    db: &PgPool,
    user: Uuid,
    id: Option<Uuid>,
    title_source: &str,
) -> Result<Uuid, ApiError> {
    if let Some(id) = id {
        return Ok(find(db, user, id).await?.id);
    }
    let source = python_trim(title_source);
    let title: String = source.chars().take(60).collect();
    let title = if title.is_empty() {
        "Nueva conversación"
    } else {
        &title
    };
    Ok(conversation_repository::create(db, user, title).await?)
}

pub(crate) async fn list(db: &PgPool, user: Uuid, page: i64, limit: i64) -> Result<Page, ApiError> {
    let offset = (page - 1).checked_mul(limit).ok_or(ApiError::Internal)?;
    let (conversations, total) = conversation_repository::list(db, user, offset, limit).await?;
    Ok(Page {
        conversations,
        total,
        page,
        limit,
        total_pages: (total + limit - 1) / limit,
    })
}

pub(crate) async fn detail(db: &PgPool, user: Uuid, id: Uuid) -> Result<Detail, ApiError> {
    let conversation = find(db, user, id).await?;
    let messages = conversation_repository::messages(db, id).await?;
    Ok(Detail {
        conversation,
        messages,
    })
}

pub(crate) async fn delete(db: &PgPool, user: Uuid, id: Uuid) -> Result<(), ApiError> {
    conversation_repository::delete(db, user, id)
        .await?
        .then_some(())
        .ok_or(NOT_FOUND)
}
