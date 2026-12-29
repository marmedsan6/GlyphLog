ALTER TABLE entries
    ADD COLUMN release_status varchar(8),
    ADD CONSTRAINT ck_entries_release_status CHECK (
        release_status IS NULL OR (type <> 'game' AND release_status IN ('finished', 'ongoing'))
    ),
    DROP CONSTRAINT ck_entries_progress_lte_total,
    ADD CONSTRAINT ck_entries_progress_lte_total CHECK (
        type = 'game' OR progress_total IS NULL OR current_progress IS NULL OR current_progress <= progress_total
    );
