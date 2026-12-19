-- The version of the last review Finance sent for an expense paid at the till.
-- An entry takes a review only when its version is higher, so one that arrives
-- late or twice changes nothing. Entries already here start at 0, as their
-- expenses do. Fresh databases get the column from pos/v2_schema.sql, so this
-- is a no-op there and can be run again.
SET @register_entry_review_version_exists := (
    SELECT COUNT(*) > 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'pos_cash_movements'
      AND column_name = 'review_version'
);
SET @register_entry_review_version_sql := IF(
    @register_entry_review_version_exists,
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN review_version INT NOT NULL DEFAULT 0'
);
PREPARE register_entry_review_version FROM @register_entry_review_version_sql;
EXECUTE register_entry_review_version;
DEALLOCATE PREPARE register_entry_review_version;
