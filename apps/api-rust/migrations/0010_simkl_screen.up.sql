-- Simkl sincroniza ahora también series y películas. A quien ya tenía activado el envío se le
-- marca lo que hay como enviado, igual que al activarlo: solo viajan los cambios nuevos.
INSERT INTO simkl_synced_entries (entry_id, user_id, external_id, status, progress, rating)
SELECT e.id, e.user_id, e.external_id, e.status, e.current_progress::int, e.rating::float8
FROM entries e JOIN simkl_connections c ON c.user_id = e.user_id AND c.send_changes
WHERE e.type IN ('series', 'movie') AND e.external_source = 'trakt'
ON CONFLICT (entry_id) DO NOTHING;
