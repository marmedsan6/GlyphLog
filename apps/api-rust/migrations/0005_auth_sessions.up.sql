-- Sesiones web con token de refresco (etapa 4, RF-5).
--
-- Una fila por token de refresco emitido. El token en claro no se guarda nunca:
-- solo su SHA-256. Al renovar, la fila queda marcada con `rotated_at` y se crea
-- otra con el mismo `family_id`, así se puede detectar la reutilización de un
-- token viejo y cerrar la familia entera.
CREATE TABLE auth_sessions (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users ON DELETE CASCADE,
    family_id uuid NOT NULL,
    token_hash bytea NOT NULL UNIQUE,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    last_used_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    expires_at timestamptz NOT NULL,
    rotated_at timestamptz,
    revoked_at timestamptz,
    user_agent text
);

CREATE INDEX auth_sessions_user_alive ON auth_sessions (user_id) WHERE revoked_at IS NULL;
CREATE INDEX auth_sessions_family ON auth_sessions (family_id);
