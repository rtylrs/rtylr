-- Register entries in any currency the business accepts (see the CREATE in
-- v2_schema.sql). Every step is guarded so a stopped run can be retried, and
-- running it again changes nothing.
--
-- amount and base_amount keep three decimals, the most any cash currency
-- takes (KWD, BHD, OMR, JOD), and one more whole digit so a lira amount that
-- fitted decimal(18,2) still fits. Widening keeps every stored value.
--
-- exchange_rate is how much of the entry's currency one unit of the base
-- buys (1 USD = 89500 LBP). An entry made offline keeps the till's rate;
-- server_exchange_rate is the business's rate in use when the entry reached
-- the server, kept when the till sent its own. rate_flag says why a manager
-- should look at the rate: 'gap' when the two differ by more than the
-- business's threshold, 'no_server_rate' when the server had none to compare.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'amount' AND (NUMERIC_SCALE < 3 OR NUMERIC_PRECISION < 19)
    ),
    'ALTER TABLE pos_cash_movements MODIFY COLUMN `amount` decimal(19,3) NOT NULL',
    'SELECT 1'
);
PREPARE register_rate_step FROM @sql;
EXECUTE register_rate_step;
DEALLOCATE PREPARE register_rate_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'base_amount' AND (NUMERIC_SCALE < 3 OR NUMERIC_PRECISION < 19)
    ),
    'ALTER TABLE pos_cash_movements MODIFY COLUMN `base_amount` decimal(19,3) DEFAULT NULL',
    'SELECT 1'
);
PREPARE register_rate_step FROM @sql;
EXECUTE register_rate_step;
DEALLOCATE PREPARE register_rate_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'server_exchange_rate'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `server_exchange_rate` decimal(24,10) DEFAULT NULL AFTER `exchange_rate`'
);
PREPARE register_rate_step FROM @sql;
EXECUTE register_rate_step;
DEALLOCATE PREPARE register_rate_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND COLUMN_NAME = 'rate_flag'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD COLUMN `rate_flag` varchar(16) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER `server_exchange_rate`'
);
PREPARE register_rate_step FROM @sql;
EXECUTE register_rate_step;
DEALLOCATE PREPARE register_rate_step;
