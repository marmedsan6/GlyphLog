-- `works` es una caché: lo de Trakt se puede volver a descargar. Las entradas no se tocan;
-- si alguna sigue vinculada a Trakt, la regla anterior no se puede poner y la bajada se para.
DELETE FROM works WHERE source IN ('trakt_show', 'trakt_film', 'simkl_show', 'simkl_film');

ALTER TABLE works
    DROP CONSTRAINT ck_works_source,
    ADD CONSTRAINT ck_works_source CHECK (source IN ('anilist', 'igdb', 'simkl', 'steam'));

ALTER TABLE entries
    DROP CONSTRAINT ck_entries_movie_status,
    DROP CONSTRAINT ck_entries_external_source_valid,
    ADD CONSTRAINT ck_entries_external_source_valid
        CHECK (external_source IS NULL OR external_source IN ('anilist', 'igdb'));
