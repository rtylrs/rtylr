-- What a manager decided about an expense paid at the till: how many times it
-- was reviewed, who reviewed it last, when, and why it was corrected.
-- review_version starts at 0 on every expense already here, and an expense
-- entered in Finance keeps 0 for good. Fresh databases get the columns from
-- finance/schema.sql, so this is a no-op there and can be run again.
SET @register_expense_review_columns_exist := (
    SELECT COUNT(*) > 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'finance_expenses'
      AND column_name = 'review_version'
);
SET @register_expense_review_columns_sql := IF(
    @register_expense_review_columns_exist,
    'SELECT 1',
    'ALTER TABLE finance_expenses
        ADD COLUMN review_version INT NOT NULL DEFAULT 0,
        ADD COLUMN reviewed_by BIGINT DEFAULT NULL,
        ADD COLUMN reviewed_at TIMESTAMP NULL DEFAULT NULL,
        ADD COLUMN review_reason VARCHAR(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL'
);
PREPARE register_expense_review_columns FROM @register_expense_review_columns_sql;
EXECUTE register_expense_review_columns;
DEALLOCATE PREPARE register_expense_review_columns;
