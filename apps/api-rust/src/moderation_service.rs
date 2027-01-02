use crate::{
    community::{ReportResolution, ResolutionAction},
    error::ApiError,
    forum::{ForumReportResolution, ForumResolutionAction, ForumTarget},
    moderation_repository as repo,
};
use sqlx::PgPool;
use uuid::Uuid;

pub(crate) async fn resolve(
    pool: &PgPool,
    admin: Uuid,
    target: Uuid,
    ReportResolution { action, seen_until }: ReportResolution,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let missing = || ApiError::Missing("No hay denuncias pendientes sobre ese comentario.");
    let author = repo::lock_author(&mut tx, target)
        .await?
        .ok_or_else(missing)?;
    if matches!(action, ResolutionAction::Suspend) && author == admin {
        return Err(ApiError::Forbidden(
            "No puedes suspender la cuenta de administración.",
        ));
    }
    if !repo::resolve(&mut tx, target, seen_until).await? {
        return Err(missing());
    }
    if !matches!(action, ResolutionAction::Dismiss) {
        repo::delete_comment(&mut tx, target).await?;
    }
    if matches!(action, ResolutionAction::Suspend) {
        repo::suspend(&mut tx, author).await?;
    }
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn unsuspend(pool: &PgPool, user: Uuid) -> Result<(), ApiError> {
    if !repo::unsuspend(&mut *pool.acquire().await?, user).await? {
        return Err(ApiError::Missing("No se encontró la cuenta suspendida."));
    }
    Ok(())
}

/// Las mismas reglas que un comentario: solo se resuelve lo leído, borrar y suspender borran lo
/// denunciado, y la cuenta de administración no se puede suspender.
pub(crate) async fn resolve_forum(
    pool: &PgPool,
    admin: Uuid,
    target: Uuid,
    ForumReportResolution { action, seen_until }: ForumReportResolution,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let missing = || ApiError::Missing("No hay denuncias pendientes sobre esa publicación.");
    let (author, kind) = repo::lock_forum_author(&mut tx, target)
        .await?
        .ok_or_else(missing)?;
    if matches!(action, ForumResolutionAction::Suspend) && author == admin {
        return Err(ApiError::Forbidden(
            "No puedes suspender la cuenta de administración.",
        ));
    }
    if !repo::resolve_forum(&mut tx, target, seen_until).await? {
        return Err(missing());
    }
    if !matches!(action, ForumResolutionAction::Dismiss) {
        match kind {
            ForumTarget::Post => repo::delete_forum_post(&mut tx, target).await?,
            ForumTarget::Reply => repo::delete_forum_reply(&mut tx, target).await?,
        }
    }
    if matches!(action, ForumResolutionAction::Suspend) {
        repo::suspend(&mut tx, author).await?;
    }
    tx.commit().await?;
    Ok(())
}
