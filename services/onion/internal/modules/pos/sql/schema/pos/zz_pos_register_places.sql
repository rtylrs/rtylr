-- Records where the cash of each Register entry came from and went to (see the
-- CREATE in v2_schema.sql). A place is a kind and an id:
--   drawer  the till of one session (id: pos_sessions.id)
--   safe    the safe of one location (id: pos_locations.id)
--   outside cash that leaves or enters the business's places (no id)
-- Every step is guarded so a stopped run can be retried.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'from_place'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `from_place` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '''' AFTER `payment_method`'
);
PREPARE register_place_step FROM @sql;
EXECUTE register_place_step;
DEALLOCATE PREPARE register_place_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'from_place_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `from_place_id` bigint DEFAULT NULL AFTER `from_place`'
);
PREPARE register_place_step FROM @sql;
EXECUTE register_place_step;
DEALLOCATE PREPARE register_place_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'to_place'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `to_place` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '''' AFTER `from_place_id`'
);
PREPARE register_place_step FROM @sql;
EXECUTE register_place_step;
DEALLOCATE PREPARE register_place_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'to_place_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `to_place_id` bigint DEFAULT NULL AFTER `to_place`'
);
PREPARE register_place_step FROM @sql;
EXECUTE register_place_step;
DEALLOCATE PREPARE register_place_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND INDEX_NAME = 'idx_pos_cash_movements_business_from_place'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD KEY `idx_pos_cash_movements_business_from_place` (`business_id`,`from_place`,`from_place_id`)'
);
PREPARE register_place_step FROM @sql;
EXECUTE register_place_step;
DEALLOCATE PREPARE register_place_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND INDEX_NAME = 'idx_pos_cash_movements_business_to_place'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD KEY `idx_pos_cash_movements_business_to_place` (`business_id`,`to_place`,`to_place_id`)'
);
PREPARE register_place_step FROM @sql;
EXECUTE register_place_step;
DEALLOCATE PREPARE register_place_step;

-- Existing entries: a drop went from the session's drawer to the location's
-- safe, a paid out left the drawer, a paid in came into it. Only rows with no
-- places yet are touched, so a retry changes nothing.
UPDATE pos_cash_movements
SET from_place = 'drawer', from_place_id = session_id, to_place = 'safe', to_place_id = branch_id
WHERE type = 'drop' AND from_place = '' AND to_place = '';

UPDATE pos_cash_movements
SET from_place = 'drawer', from_place_id = session_id, to_place = 'outside', to_place_id = NULL
WHERE type = 'cash_out' AND from_place = '' AND to_place = '';

UPDATE pos_cash_movements
SET from_place = 'outside', from_place_id = NULL, to_place = 'drawer', to_place_id = session_id
WHERE type = 'cash_in' AND from_place = '' AND to_place = '';
