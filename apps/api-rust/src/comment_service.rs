use crate::{
    account_data_repository::SNAPSHOT,
    comment_repository as repo,
    community::{BlockerReason, Comment, CommentBlocker, CommentPage, CommentWrite, ReportReason},
    entry_repository::{self, Entry, EntryStatus, EntryType},
    error::ApiError,
    friend_repository,
    profile_repository::{self, Profile},
    progress::ProgressUnit,
};
use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;

const MISSING: ApiError = ApiError::Missing("Ese comentario no existe");

fn linked(entry: Option<Entry>) -> Result<Entry, ApiError> {
    let entry = entry.ok_or(ApiError::NotFound)?;
    if entry.external_id.is_none() {
        return Err(ApiError::Missing(
            "Vincula la entrada a un catálogo para ver los comentarios.",
        ));
    }
    Ok(entry)
}

fn progress_blocker(entry: &Entry) -> Option<CommentBlocker> {
    if entry.status == EntryStatus::Completed {
        return None;
    }
    let unit = entry
        .progress_unit
        .unwrap_or_else(|| entry.r#type.fixed_unit());
    let total = entry
        .progress_total
        .or_else(|| entry.catalog_total())
        .filter(|n| *n > Decimal::ZERO);
    let capped = |n: i32| total.map_or(Decimal::from(n), |t| t.min(Decimal::from(n)));
    let minimum = match (entry.r#type, unit) {
        (EntryType::Anime | EntryType::Series, ProgressUnit::Episodes) => Some(capped(3)),
        (EntryType::Manga, ProgressUnit::Chapters) => Some(capped(5)),
        (EntryType::Manga, ProgressUnit::Volumes) => Some(Decimal::ONE),
        (EntryType::Game, ProgressUnit::Minutes) => Some(Decimal::from(120)),
        (EntryType::Game, ProgressUnit::Hours) => Some(Decimal::from(2)),
        _ => None,
    };
    let missing = minimum.map(|n| n - entry.current_progress.unwrap_or_default());
    if missing.is_some_and(|n| n <= Decimal::ZERO) {
        return None;
    }
    Some(CommentBlocker {
        reason: BlockerReason::Progress,
        minimum: minimum.map(|n| n.as_f64()),
        missing: missing.map(|n| n.as_f64()),
        unit: minimum.map(|_| unit),
    })
}

fn blocker(profile: &Profile, entry: &Entry, editing: bool) -> Option<CommentBlocker> {
    let reason = if profile.suspended {
        BlockerReason::Suspended
    } else if !editing && let Some(progress) = progress_blocker(entry) {
        return Some(progress);
    } else if !profile.email_verified {
        BlockerReason::Email
    } else if profile.username.is_none() {
        BlockerReason::Username
    } else {
        return None;
    };
    Some(CommentBlocker {
        reason,
        minimum: None,
        missing: None,
        unit: None,
    })
}

pub(crate) async fn page(
    pool: &PgPool,
    user: Uuid,
    id: Uuid,
    page: i64,
    limit: i64,
) -> Result<CommentPage, ApiError> {
    if page < 1 || !(1..=100).contains(&limit) {
        return Err(ApiError::Invalid(
            "La página empieza en 1 y el límite debe estar entre 1 y 100.".into(),
        ));
    }
    let mut tx = pool.begin_with(SNAPSHOT).await?;
    let entry = linked(entry_repository::find_owned(&mut tx, id, user).await?)?;
    let profile = profile_repository::find(&mut tx, user, false)
        .await?
        .ok_or(ApiError::NotFound)?;
    let own = repo::own(&mut tx, user, id).await?;
    let blocker = blocker(&profile, &entry, own.is_some());
    let (others, comments) = repo::others(
        &mut tx,
        user,
        &entry,
        limit,
        (page - 1).saturating_mul(limit),
    )
    .await?;
    tx.commit().await?;
    Ok(CommentPage {
        total: others + i64::from(own.is_some()),
        own,
        comments,
        page,
        limit,
        total_pages: (others + limit - 1) / limit,
        blocker,
    })
}

fn clean(text: &str) -> Result<String, ApiError> {
    let normalized = text.replace("\r\n", "\n");
    if normalized.chars().any(|c| c.is_control() && c != '\n') {
        return Err(ApiError::Invalid(
            "El comentario contiene caracteres de control.".into(),
        ));
    }
    let value = normalized.trim();
    if value.chars().count() > 1000 || value.replace("||", "").trim().is_empty() {
        return Err(ApiError::Invalid(
            "Escribe un comentario de entre 1 y 1000 caracteres.".into(),
        ));
    }
    Ok(value.to_owned())
}

pub(crate) async fn write(
    pool: &PgPool,
    user: Uuid,
    id: Uuid,
    mut input: CommentWrite,
) -> Result<Comment, ApiError> {
    let mut tx = pool.begin().await?;
    let profile = profile_repository::find(&mut tx, user, true)
        .await?
        .ok_or(ApiError::NotFound)?;
    let entry = linked(entry_repository::lock_owned(&mut tx, id, user).await?)?;
    let editing = repo::own(&mut tx, user, id).await?.is_some();
    if let Some(b) = blocker(&profile, &entry, editing) {
        return Err(b.reason.forbidden());
    }
    input.text = clean(&input.text)?;
    repo::save(&mut tx, user, &entry, input, editing).await?;
    let result = repo::own(&mut tx, user, id)
        .await?
        .ok_or(ApiError::Internal)?;
    tx.commit().await?;
    Ok(result)
}

pub(crate) async fn delete(pool: &PgPool, user: Uuid, id: Uuid) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    // Sin exigir el vínculo: lo propio se puede borrar aunque la obra se haya desvinculado.
    entry_repository::lock_owned(&mut tx, id, user)
        .await?
        .ok_or(ApiError::NotFound)?;
    if !repo::delete(&mut tx, user, id).await? {
        return Err(MISSING);
    }
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn report(
    pool: &PgPool,
    user: Uuid,
    id: Uuid,
    reason: ReportReason,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let author = repo::author(&mut tx, id).await?.ok_or(MISSING)?;
    if user == author
        || !friend_repository::lock_pair(&mut tx, user, author).await?
        || !repo::report(&mut tx, user, id, reason).await?
    {
        return Err(MISSING);
    }
    tx.commit().await?;
    Ok(())
}
