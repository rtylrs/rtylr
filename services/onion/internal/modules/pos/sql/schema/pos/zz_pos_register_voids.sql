-- Links the row that undoes a Register entry to the entry it undoes (see the
-- CREATE in v2_schema.sql). The unique key keeps it to one undo per entry.
-- Guarded so a stopped run can be retried, and running it again changes nothing.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'void_of_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `void_of_id` bigint DEFAULT NULL'
);
PREPARE register_void_step FROM @sql;
EXECUTE register_void_step;
DEALLOCATE PREPARE register_void_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND INDEX_NAME = 'uq_pos_cash_movements_void_of'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD UNIQUE KEY `uq_pos_cash_movements_void_of` (`business_id`,`void_of_id`)'
);
PREPARE register_void_step FROM @sql;
EXECUTE register_void_step;
DEALLOCATE PREPARE register_void_step;
