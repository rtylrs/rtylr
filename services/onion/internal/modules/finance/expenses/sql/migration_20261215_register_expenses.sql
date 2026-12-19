-- An expense paid at the till becomes a Finance expense. It names the Register
-- entry it came from, once per business, waits for a manager's review while it
-- already counts, and keeps what was paid when that was another currency.
-- Amounts take the shape the till's entries have: three decimal places, for
-- currencies that have three, and room for a lira amount, which passes the
-- eight whole digits of before. Fresh databases get all of it from
-- finance/schema.sql, so this is a no-op there and can be run again.
-- Existing expenses keep their value, name no source and need no review.
SET @register_expense_columns_exist := (
    SELECT COUNT(*) > 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'finance_expenses'
      AND column_name = 'source_type'
);
SET @register_expense_columns_sql := IF(
    @register_expense_columns_exist,
    'SELECT 1',
    'ALTER TABLE finance_expenses
        MODIFY amount DECIMAL(19,3) NOT NULL,
        MODIFY tax_amount DECIMAL(19,3) DEFAULT ''0.000'',
        ADD COLUMN reference VARCHAR(100) DEFAULT NULL,
        ADD COLUMN source_type VARCHAR(32) DEFAULT NULL,
        ADD COLUMN source_id BIGINT DEFAULT NULL,
        ADD COLUMN review_status VARCHAR(16) NOT NULL DEFAULT ''none'',
        ADD COLUMN original_amount DECIMAL(19,3) DEFAULT NULL,
        ADD COLUMN original_currency VARCHAR(10) DEFAULT NULL,
        ADD COLUMN exchange_rate DECIMAL(24,10) DEFAULT NULL,
        ADD UNIQUE KEY uq_finance_expenses_business_source (business_id, source_type, source_id),
        ADD KEY idx_finance_expenses_business_review (business_id, review_status, expense_date)'
);
PREPARE register_expense_columns FROM @register_expense_columns_sql;
EXECUTE register_expense_columns;
DEALLOCATE PREPARE register_expense_columns;
