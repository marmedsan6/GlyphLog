DROP TABLE comment_reports, blocks, friendships, comments;
ALTER TABLE users DROP COLUMN suspended_at, DROP COLUMN activity_visibility;
