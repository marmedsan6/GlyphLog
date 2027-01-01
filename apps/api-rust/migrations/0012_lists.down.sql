-- Se pierden las favoritas y las listas, pero ninguna obra. Haz antes una copia si las hay.
DROP TABLE list_entries;
DROP TABLE lists;
DROP INDEX entries_user_favorites;
ALTER TABLE entries DROP COLUMN favorited_at;
