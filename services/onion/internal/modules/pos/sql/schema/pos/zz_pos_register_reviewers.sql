-- User ids told about flagged History lines. NULL means the location's manager,
-- otherwise whoever can approve expenses.
SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_business_settings'
          AND COLUMN_NAME = 'register_reviewers'
    ),
    'SELECT 1',
    'ALTER TABLE pos_business_settings ADD COLUMN register_reviewers JSON NULL'
);
PREPARE register_reviewers_step FROM @sql;
EXECUTE register_reviewers_step;
DEALLOCATE PREPARE register_reviewers_step;
