-- Si alguien tiene ya dos obras con el mismo título y tipo, el índice no se puede crear y la
-- bajada se para sin borrar nada.
CREATE UNIQUE INDEX uq_entries_user_title_type ON entries (user_id, title, type);
DROP INDEX uq_entries_user_unlinked;
DROP INDEX uq_entries_user_work;
