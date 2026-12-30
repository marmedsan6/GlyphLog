-- Una entrada por obra. Antes bastaba con repetir título y tipo para que fuera un duplicado,
-- y eso impedía tener «Dune» (1984) y «Dune» (2021). Ahora manda la obra del catálogo; sin
-- ella, título, tipo y año. La API además compara las vinculadas con las que no lo están.
DO $$
DECLARE
    repeated text;
BEGIN
    SELECT string_agg(titles, '; ') INTO repeated FROM (
        SELECT string_agg(format('%s (%s)', title, id), ', ' ORDER BY created_at) AS titles
        FROM entries WHERE external_id IS NOT NULL
        GROUP BY user_id, type, external_source, external_id HAVING count(*) > 1
    ) AS works;
    IF repeated IS NOT NULL THEN
        RAISE EXCEPTION 'Hay entradas de la misma obra; decide cuál se queda: %', repeated;
    END IF;
END $$;

CREATE UNIQUE INDEX uq_entries_user_work ON entries (user_id, type, external_source, external_id)
    WHERE external_id IS NOT NULL;
CREATE UNIQUE INDEX uq_entries_user_unlinked ON entries (user_id, title, type, COALESCE(year, 0))
    WHERE external_id IS NULL;
DROP INDEX uq_entries_user_title_type;
