//! Consultas para descargar y borrar todo lo de una cuenta.

use futures_util::stream::BoxStream;
use sqlx::PgConnection;
use uuid::Uuid;

/// Para que la descarga, que son muchas consultas, sea la copia de un mismo instante.
pub(crate) const SNAPSHOT: &str = "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY";

type Rows<'a, T> = BoxStream<'a, sqlx::Result<T>>;

/// Trozos de JSON que caben siempre en memoria. Lo que puede crecer va fila a fila.
///
/// En ninguna consulta de la descarga salen los secretos (contraseña, tokens y sus hashes),
/// que no son datos de nadie y sí un riesgo dentro de un archivo.
#[derive(sqlx::FromRow)]
pub(crate) struct ExportHeader {
    pub(crate) exported_at: String,
    pub(crate) account: String,
    pub(crate) simkl: String,
}

/// Una entrada o conversación (`is_parent`), o uno de sus avances o mensajes.
#[derive(sqlx::FromRow)]
pub(crate) struct NestedRow {
    pub(crate) is_parent: bool,
    pub(crate) data: String,
}

pub(crate) async fn export_header(
    db: &mut PgConnection,
    user: Uuid,
) -> sqlx::Result<Option<ExportHeader>> {
    sqlx::query_as(
        "SELECT to_json(now())::text AS exported_at,
            json_build_object(
                'id', u.id, 'email', u.email, 'provider', u.provider, 'google_linked', u.provider_id IS NOT NULL, 'email_verified', u.email_verified, 'username', u.username,
                'bio', u.bio, 'avatar_url', '/uploads/avatars/' || NULLIF(u.avatar_filename, ''),
                'hidden_types', u.hidden_types, 'activity_visibility', u.activity_visibility, 'suspended_at', u.suspended_at, 'created_at', u.created_at)::text AS account,
            COALESCE((
                SELECT json_build_object(
                    'connected_at', k.connected_at, 'can_write', k.can_write,
                    'send_changes', k.send_changes, 'last_import_at', k.last_import_at)::text
                FROM simkl_connections k WHERE k.user_id = u.id), 'null') AS simkl
         FROM users u WHERE u.id = $1",
    )
    .bind(user)
    .fetch_optional(db)
    .await
}

pub(crate) async fn export_entry_ids(db: &mut PgConnection, user: Uuid) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar("SELECT id FROM entries WHERE user_id = $1 ORDER BY created_at, id")
        .bind(user)
        .fetch_all(db)
        .await
}

pub(crate) async fn export_conversation_ids(
    db: &mut PgConnection,
    user: Uuid,
) -> sqlx::Result<Vec<Uuid>> {
    sqlx::query_scalar("SELECT id FROM conversations WHERE user_id = $1 ORDER BY created_at, id")
        .bind(user)
        .fetch_all(db)
        .await
}

/// Cada entrada, en el orden de `ids`, seguida de sus avances.
pub(crate) fn export_entries<'a>(db: &'a mut PgConnection, ids: &'a [Uuid]) -> Rows<'a, NestedRow> {
    sqlx::query_as(
        "SELECT is_parent, data FROM (
            SELECT array_position($1, e.id) AS place, TRUE AS is_parent,
                NULL::timestamptz AS at, NULL::uuid AS id,
                json_build_object(
                    'id', e.id, 'title', e.title, 'type', e.type, 'status', e.status,
                    'rating', e.rating, 'year', e.year, 'notes', e.notes, 'genres', e.genres,
                    'season', e.season, 'cover_image', e.cover_image,
                    'progress_unit', e.progress_unit, 'progress_total', e.progress_total,
                    'current_progress', e.current_progress, 'release_status', e.release_status,
                    'external_source', e.external_source, 'external_id', e.external_id,
                    'favorited_at', e.favorited_at,
                    'created_at', e.created_at, 'updated_at', e.updated_at)::text AS data
            FROM entries e WHERE e.id = ANY($1)
            UNION ALL
            SELECT array_position($1, p.entry_id), FALSE, p.recorded_at, p.id,
                json_build_object(
                    'event_type', p.event_type, 'previous_value', p.previous_value,
                    'current_value', p.current_value, 'unit', p.unit, 'note', p.note,
                    'source', p.source, 'recorded_at', p.recorded_at)::text
            FROM progress_events p WHERE p.entry_id = ANY($1)
         ) found ORDER BY place, is_parent DESC, at, id",
    )
    .bind(ids)
    .fetch(db)
}

/// Cada conversación, en el orden de `ids`, seguida de sus mensajes.
pub(crate) fn export_conversations<'a>(
    db: &'a mut PgConnection,
    ids: &'a [Uuid],
) -> Rows<'a, NestedRow> {
    sqlx::query_as(
        "SELECT is_parent, data FROM (
            SELECT array_position($1, c.id) AS place, TRUE AS is_parent,
                NULL::timestamptz AS at, NULL::uuid AS id,
                json_build_object(
                    'id', c.id, 'title', c.title, 'created_at', c.created_at,
                    'updated_at', c.updated_at)::text AS data
            FROM conversations c WHERE c.id = ANY($1)
            UNION ALL
            SELECT array_position($1, m.conversation_id), FALSE, m.created_at, m.id,
                json_build_object(
                    'role', m.role, 'content', m.content, 'metadata', m.metadata,
                    'created_at', m.created_at)::text
            FROM chat_messages m WHERE m.conversation_id = ANY($1)
         ) found ORDER BY place, is_parent DESC, at, id",
    )
    .bind(ids)
    .fetch(db)
}

pub(crate) fn export_devices(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object(
            'name', d.device_name, 'scope', d.scope, 'revoked', d.is_revoked,
            'created_at', d.created_at, 'last_used_at', d.last_used_at)::text
         FROM device_tokens d WHERE d.user_id = $1 ORDER BY d.created_at, d.id",
    )
    .bind(user)
    .fetch(db)
}

pub(crate) fn export_sessions(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object(
            'user_agent', s.user_agent, 'created_at', s.created_at,
            'last_used_at', s.last_used_at, 'revoked_at', s.revoked_at)::text
         FROM auth_sessions s WHERE s.user_id = $1 ORDER BY s.created_at, s.id",
    )
    .bind(user)
    .fetch(db)
}

pub(crate) fn export_ai_usage(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object('kind', a.kind, 'created_at', a.created_at)::text
         FROM ai_usage a WHERE a.user_id = $1 ORDER BY a.created_at, a.id",
    )
    .bind(user)
    .fetch(db)
}

/// La captura va dentro: no hay otra dirección de la que descargarla.
pub(crate) fn export_feedback(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object(
            'kind', f.kind, 'message', f.message, 'contact_allowed', f.contact_allowed,
            'page', f.page, 'user_agent', f.user_agent, 'app_version', f.app_version,
            'screenshot', 'data:image/webp;base64,'
                || translate(encode(f.screenshot, 'base64'), E'\\n', ''),
            'created_at', f.created_at, 'done_at', f.done_at)::text
         FROM feedback f WHERE f.user_id = $1 ORDER BY f.created_at, f.id",
    )
    .bind(user)
    .fetch(db)
}

#[derive(sqlx::FromRow)]
pub(crate) struct Leftovers {
    pub(crate) avatar: Option<String>,
    pub(crate) covers: Vec<String>,
    pub(crate) simkl_tokens: Option<Vec<u8>>,
}

/// Lo que el borrado en cascada no alcanza: archivos y el permiso concedido en Simkl.
/// Hay que leerlo antes de borrar la cuenta.
pub(crate) async fn leftovers(db: &mut PgConnection, user: Uuid) -> Result<Leftovers, sqlx::Error> {
    sqlx::query_as(
        "SELECT NULLIF(avatar_filename, '') AS avatar,
                ARRAY(SELECT DISTINCT cover_image::text FROM entries
                      WHERE user_id = $1 AND cover_image LIKE '/uploads/covers/%') AS covers,
                (SELECT tokens FROM simkl_connections WHERE user_id = $1) AS simkl_tokens
         FROM users WHERE id = $1",
    )
    .bind(user)
    .fetch_one(db)
    .await
}

/// Todas las tablas cuelgan de `users` con ON DELETE CASCADE. La única que se queda es
/// `ai_calls`, el libro de gasto de la app, y pierde la referencia a la persona.
pub(crate) async fn delete(db: &mut PgConnection, user: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user)
        .execute(db)
        .await?;
    Ok(())
}

/// De esas portadas, las que aún usa la entrada de otra persona.
pub(crate) async fn covers_in_use(
    db: &mut PgConnection,
    covers: &[String],
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT DISTINCT cover_image::text FROM entries WHERE cover_image = ANY($1)")
        .bind(covers)
        .fetch_all(db)
        .await
}

pub(crate) fn export_comments(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object('id', id, 'entry_id', entry_id, 'type', type,
         'external_source', external_source, 'external_id', external_id,
         'recommended', recommended, 'text', text, 'progress', progress,
         'progress_unit', progress_unit, 'created_at', created_at, 'edited_at', edited_at)::text
         FROM comments WHERE user_id = $1 ORDER BY created_at, id",
    )
    .bind(user)
    .fetch(db)
}

pub(crate) fn export_friends(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object('username', u.username,
         'status', CASE WHEN f.accepted_at IS NOT NULL THEN 'friends'
             WHEN f.requester_id = $1 THEN 'outgoing' ELSE 'incoming' END,
         'created_at', f.created_at, 'accepted_at', f.accepted_at)::text
         FROM friendships f JOIN users u ON u.id = CASE WHEN f.requester_id = $1 THEN
             f.addressee_id ELSE f.requester_id END
         WHERE f.requester_id = $1 OR f.addressee_id = $1 ORDER BY f.created_at, u.username",
    )
    .bind(user)
    .fetch(db)
}

pub(crate) fn export_blocks(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object('username', u.username)::text FROM blocks b
         JOIN users u ON u.id = b.blocked_id WHERE b.blocker_id = $1 ORDER BY u.username",
    )
    .bind(user)
    .fetch(db)
}

pub(crate) fn export_reports(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object('target_id', target_id, 'reason', reason, 'type', type,
         'external_source', external_source, 'external_id', external_id,
         'created_at', created_at, 'resolved_at', resolved_at)::text
         FROM comment_reports WHERE reporter_id = $1 ORDER BY created_at, id",
    )
    .bind(user)
    .fetch(db)
}

pub(crate) fn export_forum_posts(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object('id', id, 'section', section, 'title', title, 'text', text,
         'work_type', work_type, 'work_source', work_source, 'work_external_id', work_external_id,
         'work_title', work_title, 'work_cover', work_cover, 'created_at', created_at,
         'edited_at', edited_at)::text
         FROM forum_posts WHERE user_id = $1 ORDER BY created_at, id",
    )
    .bind(user)
    .fetch(db)
}

pub(crate) fn export_forum_replies(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object('id', id, 'post_id', post_id, 'text', text,
         'created_at', created_at, 'edited_at', edited_at)::text
         FROM forum_replies WHERE user_id = $1 ORDER BY created_at, id",
    )
    .bind(user)
    .fetch(db)
}

pub(crate) fn export_forum_votes(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object('post_id', post_id, 'created_at', created_at)::text
         FROM forum_votes WHERE user_id = $1 ORDER BY created_at, post_id",
    )
    .bind(user)
    .fetch(db)
}

/// Las enviadas, sin el texto ajeno que se copió como prueba de la denuncia.
pub(crate) fn export_forum_reports(db: &mut PgConnection, user: Uuid) -> Rows<'_, String> {
    sqlx::query_scalar(
        "SELECT json_build_object('target_id', target_id, 'kind', kind, 'post_id', post_id,
         'post_title', post_title, 'reason', reason, 'created_at', created_at,
         'resolved_at', resolved_at)::text
         FROM forum_reports WHERE reporter_id = $1 ORDER BY created_at, id",
    )
    .bind(user)
    .fetch(db)
}
