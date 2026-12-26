-- The board's "Add column" used to send var(--flow-neutral-fg), 22 characters, into varchar(20).
-- What was kept is its first 20, which no browser can read, so the status shows no colour dot.
-- Each such status gets #6b7280, the grey the server gives a column that has no colour.
--
-- Exact value only (utf8mb4_bin, since the column's own collation ignores case). updated_at is kept.
-- Only flow_statuses: "Add column" was the one control that sent this value. flow_project_columns
-- holds it too, but has not been read since v12_status_columns.sql and is kept for rollback.
-- Safe to re-run: a second run finds nothing. Older servers read and write the new value as is.
--
-- The count is for the release log. Keep it directly under the update: the client sends a comment
-- as its own statement, which resets ROW_COUNT().

UPDATE `flow_statuses`
SET `color` = '#6b7280', `updated_at` = `updated_at`
WHERE `color` COLLATE utf8mb4_bin = 'var(--flow-neutral-f';
SELECT ROW_COUNT() AS repaired_statuses;
