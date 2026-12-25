-- A business's own order for its categories. Every row starts at 0 and reads
-- order by (position, name, id), so a business keeps today's alphabetical order
-- until it reorders; no backfill. INSTANT adds the column without copying the
-- table, and fails instead of silently copying it. A short lock wait keeps the
-- metadata lock from queueing behind long transactions for long.
-- A no-op when already applied, so a stopped run can be retried.

SET SESSION lock_wait_timeout = 10;

SET @category_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'erp_categories' AND column_name = 'position') = 0,
    'ALTER TABLE erp_categories ADD COLUMN `position` int NOT NULL DEFAULT ''0'', ALGORITHM=INSTANT', 'SELECT 1');
PREPARE category_stmt FROM @category_sql;
EXECUTE category_stmt;
DEALLOCATE PREPARE category_stmt;
