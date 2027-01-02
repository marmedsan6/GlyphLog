-- Favoritas y «Mis listas» (hito 1.2.2, ADR-045).
--
-- Favoritas no es una fila de `lists`: es una fecha en la propia entrada. Así la tienen todas
-- las cuentas, las de antes y las nuevas, y no hay nada que se pueda borrar o renombrar.
ALTER TABLE entries ADD COLUMN favorited_at timestamptz;
CREATE INDEX entries_user_favorites ON entries (user_id, favorited_at DESC)
    WHERE favorited_at IS NOT NULL;

-- `manual`: sus obras están en `list_entries`. `auto`: solo guarda los filtros y se calcula al
-- consultarla.
CREATE TABLE lists (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    name varchar(60) NOT NULL CHECK (btrim(name) <> ''),
    kind text NOT NULL CHECK (kind IN ('manual', 'auto')),
    filter_type entry_type,
    filter_status entry_status,
    filter_genre varchar(100),
    filter_min_rating smallint CHECK (filter_min_rating BETWEEN 1 AND 10),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT lists_only_auto_has_filters CHECK (
        kind = 'auto'
        OR num_nonnulls(filter_type, filter_status, filter_genre, filter_min_rating) = 0
    )
);
CREATE INDEX lists_user ON lists (user_id, created_at);

-- Borrar la lista o la entrada borra solo la fila que las une.
CREATE TABLE list_entries (
    list_id uuid NOT NULL REFERENCES lists ON DELETE CASCADE,
    entry_id uuid NOT NULL REFERENCES entries ON DELETE CASCADE,
    added_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (list_id, entry_id)
);
CREATE INDEX list_entries_entry ON list_entries (entry_id);
