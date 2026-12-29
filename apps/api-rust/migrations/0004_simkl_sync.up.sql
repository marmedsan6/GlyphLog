CREATE TABLE simkl_authorizations (
    user_id uuid PRIMARY KEY REFERENCES users ON DELETE CASCADE,
    state_hash bytea NOT NULL,
    verifier bytea NOT NULL,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '10 minutes'
);

CREATE TABLE simkl_connections (
    user_id uuid PRIMARY KEY REFERENCES users ON DELETE CASCADE,
    grant_id uuid NOT NULL UNIQUE,
    tokens bytea NOT NULL,
    expires_at timestamptz NOT NULL,
    connected_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    can_write boolean NOT NULL,
    send_changes boolean NOT NULL DEFAULT false,
    needs_reconnect boolean NOT NULL DEFAULT false,
    activities jsonb,
    last_import_at timestamptz,
    preview jsonb,
    preview_at timestamptz
);

CREATE TABLE simkl_synced_entries (
    entry_id uuid PRIMARY KEY REFERENCES entries ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES simkl_connections ON DELETE CASCADE,
    external_id text NOT NULL,
    status entry_status NOT NULL,
    progress integer,
    rating double precision,
    -- Simkl no reconoció la obra o rechazó el cambio: no se repite, pero la persona lo ve.
    unsent boolean NOT NULL DEFAULT false
);
CREATE INDEX ix_simkl_synced_user ON simkl_synced_entries(user_id);
