-- Foro (ADR-048). Solo tablas nuevas: la API anterior tiene que seguir arrancando con esta base.

CREATE TABLE forum_posts (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    section text NOT NULL CHECK (section IN ('questions', 'recommendations', 'anime_manga',
        'games', 'series_movies', 'glyphlog')),
    title text NOT NULL CHECK (char_length(title) BETWEEN 1 AND 120),
    text text NOT NULL CHECK (char_length(text) <= 4000),
    -- Copia de la obra al publicar: borrar la entrada después no toca la publicación.
    work_type entry_type,
    work_source text,
    work_external_id text,
    work_title text,
    work_cover text,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    edited_at timestamptz,
    -- De la obra, los cuatro primeros campos van todos o ninguno; la portada puede faltar.
    CHECK ((work_type IS NULL) = (work_source IS NULL)
        AND (work_type IS NULL) = (work_external_id IS NULL)
        AND (work_type IS NULL) = (work_title IS NULL))
);
CREATE INDEX forum_posts_created ON forum_posts (created_at DESC, id DESC);
CREATE INDEX forum_posts_section ON forum_posts (section, created_at DESC, id DESC);
CREATE INDEX forum_posts_user ON forum_posts (user_id, created_at DESC, id DESC);
-- «Se habla de» recorre las obras distintas, de la publicación más reciente a la más antigua.
CREATE INDEX forum_posts_work ON forum_posts
    (work_type, work_source, work_external_id, created_at DESC) WHERE work_title IS NOT NULL;

CREATE TABLE forum_replies (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    post_id uuid NOT NULL REFERENCES forum_posts(id) ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    text text NOT NULL CHECK (char_length(text) BETWEEN 1 AND 1000),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    edited_at timestamptz
);
-- El hilo va de la respuesta más antigua a la más nueva, y la última se lee al revés.
CREATE INDEX forum_replies_post ON forum_replies (post_id, created_at, id);
CREATE INDEX forum_replies_user ON forum_replies (user_id);

CREATE TABLE forum_votes (
    post_id uuid NOT NULL REFERENCES forum_posts(id) ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (post_id, user_id)
);
CREATE INDEX forum_votes_user ON forum_votes (user_id);

-- Aparte de `comment_reports` y sin clave foránea al objetivo: la prueba sobrevive al borrado
-- de la publicación o de la respuesta, pero nunca al de una de las cuentas.
CREATE TABLE forum_reports (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    target_id uuid NOT NULL,
    kind text NOT NULL CHECK (kind IN ('post', 'reply')),
    post_id uuid NOT NULL,
    post_title text NOT NULL,
    reporter_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    author_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    text text NOT NULL,
    reason text NOT NULL CHECK (reason IN ('insults', 'spoiler', 'spam', 'other')),
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    resolved_at timestamptz,
    CHECK (reporter_id <> author_id)
);
-- Una copia por cada versión denunciada: editar no cambia la prueba anterior.
CREATE UNIQUE INDEX forum_reports_version ON forum_reports (target_id, reporter_id, md5(text));
CREATE INDEX forum_reports_author ON forum_reports (author_id);
CREATE INDEX forum_reports_reporter ON forum_reports (reporter_id);
CREATE INDEX forum_reports_pending ON forum_reports (target_id, created_at DESC)
    WHERE resolved_at IS NULL;
