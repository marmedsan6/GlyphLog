//! Reglas del foro: quién puede escribir, qué se ve y qué se guarda en cada operación.
//!
//! Todo lo que se escribe toma antes las filas de las cuentas que las de las publicaciones, y
//! siempre en el mismo orden (por id), para que una suspensión o un bloqueo no se cuelen mientras
//! alguien publica, responde o vota.

use std::sync::LazyLock;

use regex::Regex;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    account_data_repository::SNAPSHOT,
    community::{BlockerReason, ReportReason},
    entry_repository,
    error::ApiError,
    forum::{
        ForumOverview, ForumPage, ForumPost, ForumPostSummary, ForumPostWrite, ForumQuery,
        ForumReply, ForumReplyPage, ForumReplyWrite, ForumSection, ForumSectionCount,
    },
    forum_repository::{self as repo, Work},
    friend_repository,
    profile_repository::{self, Profile},
};

const TITLE_MAX: usize = 120;
const TEXT_MAX: usize = 4000;
const REPLY_MAX: usize = 1000;
/// Lo que cabe en el extracto de la lista, ya con el aviso del spoiler.
const EXCERPT_MAX: usize = 200;
/// Obras distintas que enseña «Se habla de».
const TALKED_WORKS: i64 = 6;

const MISSING: ApiError = ApiError::Missing("Usuario no encontrado");
const POST_MISSING: ApiError = ApiError::Missing("Esa publicación no existe.");
const REPLY_MISSING: ApiError = ApiError::Missing("Esa respuesta no existe.");

/// Los `||trozos||` se cambian por «(spoiler)», los espacios y saltos seguidos pasan a uno y se
/// corta a 200 caracteres: la lista no manda lo que destripa la historia. Una marca sin pareja se
/// queda como texto, igual que en `splitSpoilers` de la web.
fn excerpt(text: &str) -> String {
    static HIDDEN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\|\|([\s\S]+?)\|\|").expect("expresión válida"));
    static SPACES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\s+").expect("expresión válida"));
    let covered = HIDDEN.replace_all(text, "(spoiler)");
    let joined = SPACES.replace_all(&covered, " ");
    let joined = joined.trim();
    if joined.chars().count() <= EXCERPT_MAX {
        return joined.to_owned();
    }
    let mut short: String = joined.chars().take(EXCERPT_MAX).collect();
    short.push('…');
    short
}

/// Una portada se copia solo si es de un catálogo: una subida a GlyphLog desaparece al borrar la
/// entrada y la publicación se quedaría con un enlace roto. Es la regla del perfil público sin las
/// portadas propias.
fn catalog_cover(cover: &str) -> bool {
    if cover.starts_with("/api/v1/external/images/") {
        return true;
    }
    reqwest::Url::parse(cover).is_ok_and(|url| {
        url.scheme() == "https"
            && url.host_str().is_some_and(|host| {
                ["anilist.co", "igdb.com"]
                    .iter()
                    .any(|known| host == *known || host.ends_with(&format!(".{known}")))
            })
    })
}

fn pages(total: i64, limit: i64) -> i64 {
    (total + limit - 1) / limit
}

fn summary(post: ForumPost) -> ForumPostSummary {
    ForumPostSummary {
        id: post.id,
        author: post.author,
        own: post.own,
        section: post.section,
        title: post.title,
        excerpt: excerpt(&post.text),
        work: post.work,
        votes: post.votes,
        voted: post.voted,
        replies: post.replies,
        last_reply: post.last_reply,
        created_at: post.created_at,
        edited_at: post.edited_at,
    }
}

/// Lo que impide participar, en el mismo orden y con los mismos mensajes que los comentarios.
fn blocker(profile: &Profile) -> Option<BlockerReason> {
    if profile.suspended {
        Some(BlockerReason::Suspended)
    } else if !profile.email_verified {
        Some(BlockerReason::Email)
    } else if profile.username.is_none() {
        Some(BlockerReason::Username)
    } else {
        None
    }
}

fn participate(profile: &Profile) -> Result<(), ApiError> {
    match blocker(profile) {
        Some(reason) => Err(reason.forbidden()),
        None => Ok(()),
    }
}

/// Toma la fila propia y, si hay otra persona, las dos en el orden de `lock_pair`: por id, así dos
/// personas que se responden a la vez no se quedan esperando la una a la otra.
async fn lock_users(
    db: &mut PgConnection,
    user: Uuid,
    other: Uuid,
    missing: ApiError,
) -> Result<Profile, ApiError> {
    if user == other {
        return profile_repository::find(db, user, true)
            .await?
            .ok_or(missing);
    }
    if !friend_repository::lock_pair(db, user, other).await? {
        return Err(missing);
    }
    // La fila propia ya está bloqueada por `lock_pair`.
    profile_repository::find(db, user, false)
        .await?
        .ok_or(missing)
}

fn title(raw: &str) -> Result<String, ApiError> {
    let normalized = raw.replace("\r\n", "\n");
    if normalized.chars().any(|c| c.is_control()) {
        return Err(ApiError::Invalid(
            "El título va en una sola línea, sin caracteres de control.".into(),
        ));
    }
    let value = normalized.trim();
    if value.is_empty() || value.chars().count() > TITLE_MAX {
        return Err(ApiError::Invalid(
            "El título debe tener entre 1 y 120 caracteres.".into(),
        ));
    }
    if value.replace("||", "").trim().is_empty() {
        return Err(ApiError::Invalid(
            "El título no puede ser solo marcas de spoiler.".into(),
        ));
    }
    Ok(value.to_owned())
}

/// El texto de una publicación, que puede ir vacío. Solo admite el salto de línea como carácter de
/// control, y `\r\n` pasa a `\n` como en los comentarios.
fn body(raw: &str) -> Result<String, ApiError> {
    let normalized = raw.replace("\r\n", "\n");
    if normalized.chars().any(|c| c.is_control() && c != '\n') {
        return Err(ApiError::Invalid(
            "El texto solo admite saltos de línea como carácter de control.".into(),
        ));
    }
    let value = normalized.trim();
    if value.chars().count() > TEXT_MAX {
        return Err(ApiError::Invalid(
            "El texto no puede superar los 4000 caracteres.".into(),
        ));
    }
    Ok(value.to_owned())
}

fn reply_body(raw: &str) -> Result<String, ApiError> {
    let value = body(raw)?;
    if value.is_empty() {
        return Err(ApiError::Invalid(
            "Escribe una respuesta de entre 1 y 1000 caracteres.".into(),
        ));
    }
    if value.chars().count() > REPLY_MAX {
        return Err(ApiError::Invalid(
            "La respuesta no puede superar los 1000 caracteres.".into(),
        ));
    }
    if value.replace("||", "").trim().is_empty() {
        return Err(ApiError::Invalid(
            "La respuesta no puede ser solo marcas de spoiler.".into(),
        ));
    }
    Ok(value)
}

/// La obra que se enlaza: una entrada propia y vinculada al catálogo, copiada al publicar.
async fn work(
    db: &mut PgConnection,
    user: Uuid,
    entry_id: Option<Uuid>,
) -> Result<Option<Work>, ApiError> {
    let Some(entry_id) = entry_id else {
        return Ok(None);
    };
    let entry = entry_repository::lock_owned(db, entry_id, user)
        .await?
        .ok_or(ApiError::Missing("Esa entrada no está en tu colección."))?;
    let (Some(source), Some(external_id)) =
        (entry.external_source.clone(), entry.external_id.clone())
    else {
        return Err(ApiError::Invalid(
            "Solo se puede enlazar una entrada vinculada a un catálogo.".into(),
        ));
    };
    Ok(Some(Work {
        r#type: entry.r#type,
        source,
        external_id,
        title: entry.title.clone(),
        cover: entry
            .cover_image
            .clone()
            .filter(|cover| catalog_cover(cover)),
    }))
}

pub(crate) async fn overview(pool: &PgPool, user: Uuid) -> Result<ForumOverview, ApiError> {
    let mut tx = pool.begin_with(SNAPSHOT).await?;
    let counts = repo::section_counts(&mut tx, user).await?;
    let mine = repo::mine(&mut tx, user).await?;
    let works = repo::talked_works(&mut tx, user, TALKED_WORKS).await?;
    tx.commit().await?;
    // Siempre las seis secciones, aunque estén vacías: la portada las enseña todas.
    let sections: Vec<ForumSectionCount> = ForumSection::ALL
        .into_iter()
        .map(|section| ForumSectionCount {
            section,
            count: counts
                .iter()
                .find(|(found, _)| *found == section)
                .map_or(0, |(_, count)| *count),
        })
        .collect();
    Ok(ForumOverview {
        total: sections.iter().map(|section| section.count).sum(),
        mine,
        sections,
        works,
    })
}

pub(crate) async fn page(
    pool: &PgPool,
    user: Uuid,
    query: ForumQuery,
) -> Result<ForumPage, ApiError> {
    let mut tx = pool.begin_with(SNAPSHOT).await?;
    let (total, posts) = repo::page(&mut tx, user, &query).await?;
    tx.commit().await?;
    Ok(ForumPage {
        posts: posts.into_iter().map(summary).collect(),
        total,
        page: query.page,
        limit: query.limit,
        total_pages: pages(total, query.limit),
    })
}

pub(crate) async fn post(pool: &PgPool, user: Uuid, id: Uuid) -> Result<ForumPost, ApiError> {
    let mut tx = pool.begin_with(SNAPSHOT).await?;
    let post = repo::post(&mut tx, user, id).await?.ok_or(POST_MISSING)?;
    tx.commit().await?;
    Ok(post)
}

pub(crate) async fn publish(
    pool: &PgPool,
    user: Uuid,
    input: ForumPostWrite,
) -> Result<ForumPost, ApiError> {
    let mut tx = pool.begin().await?;
    let profile = profile_repository::find(&mut tx, user, true)
        .await?
        .ok_or(MISSING)?;
    participate(&profile)?;
    let title = title(&input.title)?;
    let text = body(&input.text)?;
    // Al publicar no hay obra que conservar: `keep_work` no hace nada.
    let work = work(&mut tx, user, input.entry_id).await?;
    let id = repo::insert_post(&mut tx, user, input.section, &title, &text, work.as_ref()).await?;
    let post = repo::post(&mut tx, user, id)
        .await?
        .ok_or(ApiError::Internal)?;
    tx.commit().await?;
    Ok(post)
}

pub(crate) async fn edit(
    pool: &PgPool,
    user: Uuid,
    id: Uuid,
    input: ForumPostWrite,
) -> Result<ForumPost, ApiError> {
    let mut tx = pool.begin().await?;
    let profile = profile_repository::find(&mut tx, user, true)
        .await?
        .ok_or(MISSING)?;
    participate(&profile)?;
    let owner = repo::lock_post(&mut tx, id).await?.ok_or(POST_MISSING)?;
    if owner.user_id != user {
        return Err(POST_MISSING);
    }
    let title = title(&input.title)?;
    let text = body(&input.text)?;
    let work = if input.keep_work {
        owner.work()
    } else {
        work(&mut tx, user, input.entry_id).await?
    };
    repo::update_post(&mut tx, id, input.section, &title, &text, work.as_ref()).await?;
    let post = repo::post(&mut tx, user, id)
        .await?
        .ok_or(ApiError::Internal)?;
    tx.commit().await?;
    Ok(post)
}

/// Borrar lo propio se puede siempre, también suspendido: no se comprueba la participación.
pub(crate) async fn delete(pool: &PgPool, user: Uuid, id: Uuid) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    if !repo::delete_post(&mut tx, user, id).await? {
        return Err(POST_MISSING);
    }
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn vote(pool: &PgPool, user: Uuid, id: Uuid, add: bool) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let author = repo::post_author(&mut tx, id).await?.ok_or(POST_MISSING)?;
    if author == user {
        return Err(ApiError::Forbidden(
            "No puedes votar tu propia publicación.",
        ));
    }
    let profile = lock_users(&mut tx, user, author, POST_MISSING).await?;
    participate(&profile)?;
    // La publicación se bloquea después de las cuentas: si se borra mientras se espera, 404.
    if repo::lock_visible_post(&mut tx, user, id).await?.is_none() {
        return Err(POST_MISSING);
    }
    repo::vote(&mut tx, id, user, add).await?;
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn replies(
    pool: &PgPool,
    user: Uuid,
    id: Uuid,
    page: i64,
    limit: i64,
) -> Result<ForumReplyPage, ApiError> {
    if page < 1 || !(1..=100).contains(&limit) {
        return Err(ApiError::Invalid(
            "La página empieza en 1 y el límite debe estar entre 1 y 100.".into(),
        ));
    }
    let mut tx = pool.begin_with(SNAPSHOT).await?;
    if !repo::visible(&mut tx, user, id).await? {
        return Err(POST_MISSING);
    }
    let (total, replies) =
        repo::replies(&mut tx, user, id, limit, (page - 1).saturating_mul(limit)).await?;
    tx.commit().await?;
    Ok(ForumReplyPage {
        replies,
        total,
        page,
        limit,
        total_pages: pages(total, limit),
    })
}

pub(crate) async fn reply(
    pool: &PgPool,
    user: Uuid,
    post: Uuid,
    input: ForumReplyWrite,
) -> Result<ForumReply, ApiError> {
    let mut tx = pool.begin().await?;
    let author = repo::post_author(&mut tx, post)
        .await?
        .ok_or(POST_MISSING)?;
    let profile = lock_users(&mut tx, user, author, POST_MISSING).await?;
    if repo::lock_visible_post(&mut tx, user, post)
        .await?
        .is_none()
    {
        return Err(POST_MISSING);
    }
    participate(&profile)?;
    let text = reply_body(&input.text)?;
    let id = repo::insert_reply(&mut tx, post, user, &text).await?;
    let reply = repo::reply(&mut tx, user, id)
        .await?
        .ok_or(ApiError::Internal)?;
    tx.commit().await?;
    Ok(reply)
}

pub(crate) async fn edit_reply(
    pool: &PgPool,
    user: Uuid,
    id: Uuid,
    input: ForumReplyWrite,
) -> Result<ForumReply, ApiError> {
    let mut tx = pool.begin().await?;
    let profile = profile_repository::find(&mut tx, user, true)
        .await?
        .ok_or(MISSING)?;
    participate(&profile)?;
    if repo::lock_reply(&mut tx, id).await? != Some(user) {
        return Err(REPLY_MISSING);
    }
    let text = reply_body(&input.text)?;
    repo::update_reply(&mut tx, id, &text).await?;
    let reply = repo::reply(&mut tx, user, id)
        .await?
        .ok_or(ApiError::Internal)?;
    tx.commit().await?;
    Ok(reply)
}

pub(crate) async fn delete_reply(pool: &PgPool, user: Uuid, id: Uuid) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    if !repo::delete_reply(&mut tx, user, id).await? {
        return Err(REPLY_MISSING);
    }
    tx.commit().await?;
    Ok(())
}

/// Denunciar solo pide sesión: igual que en los comentarios, no hace falta poder participar.
pub(crate) async fn report_post(
    pool: &PgPool,
    user: Uuid,
    id: Uuid,
    reason: ReportReason,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let author = repo::post_author(&mut tx, id).await?.ok_or(POST_MISSING)?;
    if author == user {
        return Err(POST_MISSING);
    }
    lock_users(&mut tx, user, author, POST_MISSING).await?;
    if !repo::report_post(&mut tx, user, id, reason).await? {
        return Err(POST_MISSING);
    }
    tx.commit().await?;
    Ok(())
}

pub(crate) async fn report_reply(
    pool: &PgPool,
    user: Uuid,
    id: Uuid,
    reason: ReportReason,
) -> Result<(), ApiError> {
    let mut tx = pool.begin().await?;
    let author = repo::reply_author(&mut tx, id)
        .await?
        .ok_or(REPLY_MISSING)?;
    if author == user {
        return Err(REPLY_MISSING);
    }
    lock_users(&mut tx, user, author, REPLY_MISSING).await?;
    if !repo::report_reply(&mut tx, user, id, reason).await? {
        return Err(REPLY_MISSING);
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_extracto_tapa_los_spoilers_y_junta_espacios_y_saltos() {
        assert_eq!(
            excerpt("Al final ||muere\nAce|| y ||ya||."),
            "Al final (spoiler) y (spoiler)."
        );
        assert_eq!(
            excerpt("  dos\n\nlíneas\t\tseguidas  "),
            "dos líneas seguidas"
        );
        // Una marca sin pareja se queda como texto, como en la web.
        assert_eq!(excerpt("a || b"), "a || b");
        assert_eq!(excerpt("||a|| ||b||"), "(spoiler) (spoiler)");
    }

    #[test]
    fn el_extracto_se_corta_a_doscientos_con_puntos_suspensivos() {
        let long = "ñ".repeat(EXCERPT_MAX);
        assert_eq!(excerpt(&long), long);
        let longer = format!("{long}ñ");
        let cut = excerpt(&longer);
        assert_eq!(cut.chars().count(), EXCERPT_MAX + 1);
        assert!(cut.ends_with('…'));
        assert_eq!(cut.chars().take(EXCERPT_MAX).collect::<String>(), long);
        // El spoiler cuenta como su aviso, no como el texto tapado.
        let many = format!("||{}||", "x".repeat(400));
        assert_eq!(excerpt(&many), "(spoiler)");
    }

    #[test]
    fn solo_se_copian_portadas_de_catalogos() {
        for cover in [
            "/api/v1/external/images/trakt/a",
            "https://s4.anilist.co/f.jpg",
            "https://images.igdb.com/a.jpg",
        ] {
            assert!(catalog_cover(cover), "{cover}");
        }
        for cover in [
            "/uploads/covers/a.webp",
            "https://espia.example/a.png",
            "https://anilist.co.espia.example/a.png",
            "https://falsoanilist.co/a.png",
            "http://s4.anilist.co/f.jpg",
            "",
        ] {
            assert!(!catalog_cover(cover), "{cover}");
        }
    }

    #[test]
    fn el_titulo_y_la_respuesta_solo_de_marcas_no_valen() {
        assert_eq!(title("  hola ").unwrap(), "hola");
        assert_eq!(
            title(&"ñ".repeat(TITLE_MAX)).unwrap().chars().count(),
            TITLE_MAX
        );
        for invalid in [
            "",
            "   ",
            "|| ||",
            &"ñ".repeat(TITLE_MAX + 1),
            "dos\nlíneas",
            "a\tb",
            "a\rb",
        ] {
            assert!(
                matches!(title(invalid), Err(ApiError::Invalid(_))),
                "{invalid:?}"
            );
        }
        assert_eq!(reply_body("  ||a||\r\nb ").unwrap(), "||a||\nb");
        for invalid in ["", "  ", "||||", &"ñ".repeat(REPLY_MAX + 1), "\0"] {
            assert!(
                matches!(reply_body(invalid), Err(ApiError::Invalid(_))),
                "{invalid:?}"
            );
        }
        // El texto de una publicación sí puede ir vacío.
        assert_eq!(body("  ").unwrap(), "");
        assert!(matches!(
            body(&"ñ".repeat(TEXT_MAX + 1)),
            Err(ApiError::Invalid(_))
        ));
    }
}
