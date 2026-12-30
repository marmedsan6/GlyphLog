//! Consultas para descargar y borrar todo lo de una cuenta.

use sqlx::PgConnection;
use uuid::Uuid;

/// Todo lo que GlyphLog guarda de una persona, ya en JSON.
///
/// Lo monta PostgreSQL en una sola consulta: así la copia es de un mismo instante y
/// no hay que pasar cada tabla por Rust. Quedan fuera los secretos (contraseña,
/// tokens y sus hashes), que no son datos de nadie y sí un riesgo dentro de un archivo.
///
/// Sin fila, la cuenta no existe. `Some(None)` si el JSON pasa de `max_bytes`: entonces no
/// sale de PostgreSQL.
pub(crate) async fn export(
    db: &mut PgConnection,
    user: Uuid,
    max_bytes: i32,
) -> Result<Option<Option<String>>, sqlx::Error> {
    sqlx::query_scalar(
        // MATERIALIZED: el JSON se monta una vez, no una por cada uso.
        "WITH copy AS MATERIALIZED (SELECT json_build_object(
            'exported_at', now(),
            'account', json_build_object(
                'id', u.id, 'email', u.email, 'provider', u.provider, 'username', u.username,
                'bio', u.bio, 'avatar_url', '/uploads/avatars/' || NULLIF(u.avatar_filename, ''),
                'created_at', u.created_at),
            'entries', COALESCE((
                SELECT json_agg(json_build_object(
                    'id', e.id, 'title', e.title, 'type', e.type, 'status', e.status,
                    'rating', e.rating, 'year', e.year, 'notes', e.notes, 'genres', e.genres,
                    'season', e.season, 'cover_image', e.cover_image,
                    'progress_unit', e.progress_unit, 'progress_total', e.progress_total,
                    'current_progress', e.current_progress, 'release_status', e.release_status,
                    'external_source', e.external_source, 'external_id', e.external_id,
                    'created_at', e.created_at, 'updated_at', e.updated_at,
                    'history', COALESCE((
                        SELECT json_agg(json_build_object(
                            'event_type', p.event_type, 'previous_value', p.previous_value,
                            'current_value', p.current_value, 'unit', p.unit, 'note', p.note,
                            'source', p.source, 'recorded_at', p.recorded_at
                        ) ORDER BY p.recorded_at, p.id)
                        FROM progress_events p WHERE p.entry_id = e.id), '[]')
                ) ORDER BY e.created_at, e.id)
                FROM entries e WHERE e.user_id = u.id), '[]'),
            'conversations', COALESCE((
                SELECT json_agg(json_build_object(
                    'id', c.id, 'title', c.title, 'created_at', c.created_at,
                    'updated_at', c.updated_at,
                    'messages', COALESCE((
                        SELECT json_agg(json_build_object(
                            'role', m.role, 'content', m.content, 'metadata', m.metadata,
                            'created_at', m.created_at
                        ) ORDER BY m.created_at, m.id)
                        FROM chat_messages m WHERE m.conversation_id = c.id), '[]')
                ) ORDER BY c.created_at, c.id)
                FROM conversations c WHERE c.user_id = u.id), '[]'),
            'devices', COALESCE((
                SELECT json_agg(json_build_object(
                    'name', d.device_name, 'scope', d.scope, 'revoked', d.is_revoked,
                    'created_at', d.created_at, 'last_used_at', d.last_used_at
                ) ORDER BY d.created_at, d.id)
                FROM device_tokens d WHERE d.user_id = u.id), '[]'),
            'sessions', COALESCE((
                SELECT json_agg(json_build_object(
                    'user_agent', s.user_agent, 'created_at', s.created_at,
                    'last_used_at', s.last_used_at, 'revoked_at', s.revoked_at
                ) ORDER BY s.created_at, s.id)
                FROM auth_sessions s WHERE s.user_id = u.id), '[]'),
            'ai_usage', COALESCE((
                SELECT json_agg(json_build_object('kind', a.kind, 'created_at', a.created_at)
                    ORDER BY a.created_at, a.id)
                FROM ai_usage a WHERE a.user_id = u.id), '[]'),
            'simkl', (
                SELECT json_build_object(
                    'connected_at', k.connected_at, 'can_write', k.can_write,
                    'send_changes', k.send_changes, 'last_import_at', k.last_import_at)
                FROM simkl_connections k WHERE k.user_id = u.id)
        )::text AS data
        FROM users u WHERE u.id = $1)
        SELECT CASE WHEN octet_length(data) <= $2 THEN data END FROM copy",
    )
    .bind(user)
    .bind(max_bytes)
    .fetch_optional(db)
    .await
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
