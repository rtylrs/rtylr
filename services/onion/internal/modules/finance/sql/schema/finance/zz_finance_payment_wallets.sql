-- A customer may settle invoices at the till by Whish or OMT, the wallet and
-- transfer services the tills take beside cash and card. The journal books
-- them like every non cash method, to Bank. The reference index lets a till's
-- payment, which may span several invoices under one reference, be found again
-- when it is retried. Guarded so running it again changes nothing.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_payments' AND COLUMN_NAME = 'method'
          AND COLUMN_TYPE NOT LIKE '%''whish''%'
    ),
    'ALTER TABLE finance_payments MODIFY COLUMN `method` enum(''cash'',''bank_transfer'',''card'',''cheque'',''online'',''other'',''whish'',''omt'') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL',
    'SELECT 1'
);
PREPARE finance_payment_wallets_step FROM @sql;
EXECUTE finance_payment_wallets_step;
DEALLOCATE PREPARE finance_payment_wallets_step;

SET @sql := IF(
    NOT EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_payments'
          AND INDEX_NAME = 'idx_finance_payments_business_reference'
    ),
    'ALTER TABLE finance_payments ADD KEY `idx_finance_payments_business_reference` (`business_id`,`reference`)',
    'SELECT 1'
);
PREPARE finance_payment_wallets_step FROM @sql;
EXECUTE finance_payment_wallets_step;
DEALLOCATE PREPARE finance_payment_wallets_step;
