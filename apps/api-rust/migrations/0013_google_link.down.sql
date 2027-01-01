-- La versión anterior solo busca Google en cuentas de origen google.
UPDATE users SET provider_id = NULL WHERE provider = 'local';
CREATE UNIQUE INDEX ix_users_provider_provider_id ON users (provider, provider_id) WHERE provider_id IS NOT NULL;
DROP INDEX users_google_sub;
