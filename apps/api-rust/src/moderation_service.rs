use crate::{
    community::{ReportResolution, ResolutionAction},
    error::ApiError,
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
