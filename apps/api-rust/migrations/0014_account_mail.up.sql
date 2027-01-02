ALTER TABLE users ADD COLUMN email_verified boolean NOT NULL DEFAULT false;
UPDATE users SET email_verified = true WHERE provider = 'google' OR provider_id IS NOT NULL;

CREATE TABLE account_mail_tokens (
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    purpose text NOT NULL CHECK (purpose IN ('recover', 'confirm')),
    token_hash bytea NOT NULL UNIQUE,
    expires_at timestamptz NOT NULL,
    PRIMARY KEY (user_id, purpose)
);

-- La baja elimina los enlaces, pero no devuelve cuota global al remitente.
CREATE TABLE account_mail_sends (
    user_id uuid REFERENCES users(id) ON DELETE SET NULL,
    purpose text NOT NULL CHECK (purpose IN ('recover', 'confirm')),
    sent_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
