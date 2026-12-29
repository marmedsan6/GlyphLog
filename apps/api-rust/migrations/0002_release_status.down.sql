-- SQLx ejecuta la bajada en una transacción. No recortar horas ni alterar estimaciones.
LOCK TABLE entries IN ACCESS EXCLUSIVE MODE;
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM entries WHERE type = 'game' AND current_progress > progress_total) THEN
        RAISE EXCEPTION 'No se puede revertir la 0002. Hay juegos con más horas que su total. Revisa sus estimaciones antes de reintentar.';
    END IF;
END $$;

ALTER TABLE entries
    DROP COLUMN release_status,
    DROP CONSTRAINT ck_entries_progress_lte_total,
    ADD CONSTRAINT ck_entries_progress_lte_total CHECK (
        progress_total IS NULL OR current_progress IS NULL OR current_progress <= progress_total
    );
