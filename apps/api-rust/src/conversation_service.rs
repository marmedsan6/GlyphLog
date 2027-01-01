//! Propiedad, título y paginación de las conversaciones.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    conversation_repository::{self, Conversation, Message},
    error::ApiError,
    import_input::python_trim,
};

/// Orígenes de las URL que el catálogo pone en una recomendación.
const CATALOG_URLS: [(&str, &[&str]); 2] = [
    (
        "cover_image_url",
        &["https://s4.anilist.co/", "https://images.igdb.com/"],
    ),
    (
        "external_url",
        &["https://anilist.co/", "https://www.igdb.com/"],
    ),
];

const NOT_FOUND: ApiError = ApiError::Missing("Conversación no encontrada");

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = PaginatedConversationsResponse)]
pub(crate) struct Page {
    conversations: Vec<Conversation>,
    total: i64,
    page: i64,
    limit: i64,
    total_pages: i64,
}

#[derive(utoipa::ToSchema, Serialize)]
#[schema(as = ConversationResponse)]
pub(crate) struct Detail {
    #[serde(flatten)]
    conversation: Conversation,
    messages: Vec<Message>,
    /// La conversación es larga y faltan sus mensajes más antiguos.
    truncated: bool,
}

pub(crate) async fn find(db: &PgPool, user: Uuid, id: Uuid) -> Result<Conversation, ApiError> {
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
    let offset = (page - 1)
        .checked_mul(limit)
        .ok_or_else(|| ApiError::Invalid("page está fuera de rango".into()))?;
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
    let mut messages = conversation_repository::messages(db, id).await?;
    let truncated = match messages.first() {
        Some(first) => conversation_repository::has_older(db, id, first).await?,
        None => false,
    };
    let mut owned = None;
    for message in &mut messages {
        if let Some(metadata) = &mut message.metadata {
            keep_catalog_urls(metadata);
            if let Some(items) = metadata.get_mut("candidates").and_then(Value::as_array_mut) {
                for value in items {
                    if let Ok(mut item) = crate::listing_service::ListingItem::deserialize(&*value)
                    {
                        if owned.is_none() {
                            let turn = crate::collection_turn::read().await?;
                            owned =
                                Some((turn, crate::works_repository::owned_works(db, user).await?));
                        }
                        item.refresh(&owned.as_ref().unwrap().1);
                        value["entry_id"] = serde_json::json!(item.entry_id);
                    }
                }
            }
        }
    }
    Ok(Detail {
        conversation,
        messages,
        truncated,
    })
}

/// Las conversaciones antiguas pueden guardar URL escritas por el modelo, que la web cargaría
/// o enlazaría al abrirlas. Las nuevas ya solo llevan las del catálogo.
fn keep_catalog_urls(metadata: &mut Value) {
    let recommendations = metadata
        .get_mut("recommendations")
        .and_then(Value::as_array_mut);
    for item in recommendations.into_iter().flatten() {
        for (field, origins) in CATALOG_URLS {
            if let Some(url) = item.get_mut(field)
                && !url
                    .as_str()
                    .is_some_and(|url| origins.iter().any(|origin| url.starts_with(origin)))
            {
                *url = Value::Null;
            }
        }
    }
}

pub(crate) async fn delete(db: &PgPool, user: Uuid, id: Uuid) -> Result<(), ApiError> {
    conversation_repository::delete(db, user, id)
        .await?
        .then_some(())
        .ok_or(NOT_FOUND)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stored_recommendations_only_keep_catalog_urls() {
        let mut metadata = json!({"recommendations": [
            {"title": "A", "cover_image_url": "https://evil.example/p.png?d=x",
             "external_url": "javascript:alert(1)"},
            {"title": "B", "cover_image_url": "https://s4.anilist.co.evil.example/p.png",
             "external_url": null},
            {"title": "C", "cover_image_url": "https://s4.anilist.co/file/c.jpg",
             "external_url": "https://www.igdb.com/games/c"},
        ]});
        keep_catalog_urls(&mut metadata);
        assert_eq!(
            metadata,
            json!({"recommendations": [
                {"title": "A", "cover_image_url": null, "external_url": null},
                {"title": "B", "cover_image_url": null, "external_url": null},
                {"title": "C", "cover_image_url": "https://s4.anilist.co/file/c.jpg",
                 "external_url": "https://www.igdb.com/games/c"},
            ]})
        );

        let mut empty = Value::Null;
        keep_catalog_urls(&mut empty);
        assert_eq!(empty, Value::Null);
    }
}
