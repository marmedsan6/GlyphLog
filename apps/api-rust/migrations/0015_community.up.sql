ALTER TABLE users
    ADD COLUMN activity_visibility text NOT NULL DEFAULT 'friends'
        CHECK (activity_visibility IN ('friends', 'members', 'nobody')),
    ADD COLUMN suspended_at timestamptz;

CREATE TABLE comments (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    entry_id uuid NOT NULL UNIQUE REFERENCES entries(id) ON DELETE CASCADE,
    type entry_type NOT NULL,
    external_source text NOT NULL,
    external_id text NOT NULL,
    recommended boolean NOT NULL,
    text text NOT NULL CHECK (char_length(text) BETWEEN 1 AND 1000),
    progress numeric(10,2),
    progress_unit progress_unit,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    edited_at timestamptz
);
CREATE INDEX comments_work ON comments (type, external_source, external_id, created_at, id);
CREATE INDEX comments_user ON comments (user_id);

CREATE TABLE friendships (
    requester_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    addressee_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- Foto al enviarla. Contarlas al abrir la solicitud dejaría averiguar qué obras tiene quien la
    -- envió: bastaría con añadir una a la colección propia y mirar si el número sube.
    common_works integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    accepted_at timestamptz,
    CHECK (requester_id <> addressee_id)
);
CREATE UNIQUE INDEX friendships_pair ON friendships
    (least(requester_id, addressee_id), greatest(requester_id, addressee_id));
CREATE INDEX friendships_requester ON friendships (requester_id);
CREATE INDEX friendships_addressee ON friendships (addressee_id);

CREATE TABLE blocks (
    blocker_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    blocked_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (blocker_id, blocked_id),
    CHECK (blocker_id <> blocked_id)
);
CREATE INDEX blocks_blocked ON blocks (blocked_id);

-- La prueba sobrevive al borrado del comentario, pero nunca al de una de las cuentas.
CREATE TABLE comment_reports (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    target_id uuid NOT NULL,
    reporter_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    author_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    text text NOT NULL,
    entry_title text NOT NULL,
    type entry_type NOT NULL,
    external_source text NOT NULL,
    external_id text NOT NULL,
    reason text NOT NULL CHECK (reason IN ('insults', 'spoiler', 'spam', 'other')),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    resolved_at timestamptz,
    CHECK (reporter_id <> author_id)
);
-- Una copia por cada versión denunciada: editar el comentario no cambia la prueba anterior.
CREATE UNIQUE INDEX comment_reports_version
    ON comment_reports (target_id, reporter_id, md5(text));
CREATE INDEX comment_reports_author ON comment_reports (author_id);
CREATE INDEX comment_reports_reporter ON comment_reports (reporter_id);
CREATE INDEX comment_reports_pending ON comment_reports (target_id, created_at DESC)
    WHERE resolved_at IS NULL;
