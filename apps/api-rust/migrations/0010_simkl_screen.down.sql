-- La versión anterior solo mira el anime. Las listas de series y películas ya leídas se olvidan
-- para volver a pedirlas enteras si se actualiza otra vez.
DELETE FROM simkl_synced_entries s USING entries e
WHERE e.id = s.entry_id AND e.type IN ('series', 'movie');
UPDATE simkl_connections SET activities = activities - 'lists', preview = NULL, preview_at = NULL;
