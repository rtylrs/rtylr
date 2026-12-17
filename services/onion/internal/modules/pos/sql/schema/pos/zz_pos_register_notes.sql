-- The note a cashier adds to the reason they picked for a Register entry (see
-- the CREATE in v2_schema.sql). It is kept apart from description, which says
-- what was bought or paid for. Guarded so a stopped run can be retried, and
-- running it again changes nothing.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'note'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `note` text CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci AFTER `reason`'
);
PREPARE register_note_step FROM @sql;
EXECUTE register_note_step;
DEALLOCATE PREPARE register_note_step;
