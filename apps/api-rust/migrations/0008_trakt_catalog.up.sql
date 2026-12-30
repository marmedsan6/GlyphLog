-- Trakt es el catálogo de series y películas. Numera unas y otras por separado, así que la
-- serie 1388 y la película 1388 son obras distintas: en `works` cada una lleva su origen.
-- Lo mismo con las notas de Simkl, que se guardan con el id de la entrada.
ALTER TABLE entries
    DROP CONSTRAINT ck_entries_external_source_valid,
    ADD CONSTRAINT ck_entries_external_source_valid
        CHECK (external_source IS NULL OR external_source IN ('anilist', 'igdb', 'trakt')),
    ADD CONSTRAINT ck_entries_movie_status
        CHECK (type <> 'movie' OR status IN ('plan_to_watch', 'completed', 'dropped'));

ALTER TABLE works
    DROP CONSTRAINT ck_works_source,
    ADD CONSTRAINT ck_works_source CHECK (source IN (
        'anilist', 'igdb', 'simkl', 'steam',
        'trakt_show', 'trakt_film', 'simkl_show', 'simkl_film'
    ));
