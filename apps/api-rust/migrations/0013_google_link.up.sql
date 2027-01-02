-- provider conserva el origen del alta. El sub es único incluso entre orígenes.
CREATE UNIQUE INDEX users_google_sub ON users (provider_id) WHERE provider_id IS NOT NULL;
DROP INDEX ix_users_provider_provider_id;
