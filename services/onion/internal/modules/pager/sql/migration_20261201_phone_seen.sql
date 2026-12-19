-- When the customer's page last asked about the ticket, so the board can tell
-- the staff whether the phone is still following it. Guarded so a stopped run
-- can be retried.

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_tickets' AND column_name = 'phone_seen_at'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    'ALTER TABLE pager_tickets ADD COLUMN phone_seen_at timestamp(3) NULL DEFAULT NULL AFTER expected_ready_at');
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;
