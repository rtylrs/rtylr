-- An invoice paid from the customer's store credit is recorded with method
-- store_credit. The journal books it to Customer deposits and credit (2300),
-- never to Bank. Runs after zz_finance_payment_wallets.sql, which adds Whish
-- and OMT, so it keeps them. Guarded so running it again changes nothing.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_payments' AND COLUMN_NAME = 'method'
          AND COLUMN_TYPE NOT LIKE '%''store_credit''%'
    ),
    'ALTER TABLE finance_payments MODIFY COLUMN `method` enum(''cash'',''bank_transfer'',''card'',''cheque'',''online'',''other'',''whish'',''omt'',''store_credit'') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL',
    'SELECT 1'
);
PREPARE finance_payment_store_credit_step FROM @sql;
EXECUTE finance_payment_store_credit_step;
DEALLOCATE PREPARE finance_payment_store_credit_step;
