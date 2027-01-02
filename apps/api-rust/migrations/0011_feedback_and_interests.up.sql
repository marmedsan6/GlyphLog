-- Hito 1.2.1: qué tipos no quiere ver cada persona, y los mensajes de «¿Echas algo en falta?».

-- Se guarda lo apagado y no lo encendido: si algún día hay un tipo nuevo, sale encendido.
-- Siempre queda al menos uno de los cinco.
ALTER TABLE users ADD COLUMN hidden_types entry_type[] NOT NULL DEFAULT '{}'
    CONSTRAINT ck_users_hidden_types CHECK (cardinality(hidden_types) < 5);

-- La captura va aquí y no en `uploads`, que se sirve sin sesión: así solo sale por la ruta del
-- buzón, entra en la copia de la base de datos y se borra con la cuenta (ADR-044).
CREATE TABLE feedback (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    kind varchar(20) NOT NULL CONSTRAINT ck_feedback_kind CHECK (kind IN ('missing', 'bug', 'other')),
    message text NOT NULL CONSTRAINT ck_feedback_message CHECK (char_length(message) BETWEEN 1 AND 2000),
    contact_allowed boolean NOT NULL,
    page varchar(300),
    user_agent varchar(400),
    app_version varchar(40),
    screenshot bytea,
    created_at timestamptz NOT NULL DEFAULT now(),
    done_at timestamptz
);
-- El límite de envíos mira los últimos de cada persona.
CREATE INDEX ix_feedback_user_created ON feedback (user_id, created_at);
CREATE INDEX ix_feedback_pending ON feedback (created_at) WHERE done_at IS NULL;
