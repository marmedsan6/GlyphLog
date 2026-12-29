-- Datos de catálogo compartidos entre usuarios: una fila por obra y fuente. `external_id` es
-- siempre el id del catálogo de la entrada (AniList o IGDB), también en lo que aportan Simkl y
-- Steam. `data` vacío significa que la fuente respondió que no tiene la obra.
CREATE TABLE works (
    source varchar(10) NOT NULL,
    external_id varchar(32) NOT NULL,
    data jsonb NOT NULL,
    fetched_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT works_pkey PRIMARY KEY (source, external_id),
    CONSTRAINT ck_works_source CHECK (source IN ('anilist', 'igdb', 'simkl', 'steam'))
);

-- El total que crece se propaga a las entradas de esa obra.
CREATE INDEX ix_entries_external_ref ON entries (external_source, external_id)
    WHERE external_id IS NOT NULL;
