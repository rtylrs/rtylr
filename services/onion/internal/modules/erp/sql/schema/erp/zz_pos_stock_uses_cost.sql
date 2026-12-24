-- When a stock use happened (UTC; NULL means when it arrived) and what the
-- stock had cost, read from the cost layers it used up. Those layers are gone
-- afterwards, so the cost is kept here whether or not it is posted to Finance.
-- cost_state is full, partial (some of the stock has no known cost), none, or
-- other_currency (the products are costed in another currency than the
-- business). cost is NULL unless something is known. Entries recorded before
-- these columns keep NULL in all of them. Guarded so a stopped run can be
-- retried, and running it again changes nothing.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_stock_uses'
          AND COLUMN_NAME = 'occurred_at'
    ),
    'SELECT 1',
    'ALTER TABLE pos_stock_uses ADD COLUMN `occurred_at` datetime DEFAULT NULL AFTER `created_at`'
);
PREPARE stock_use_cost_step FROM @sql;
EXECUTE stock_use_cost_step;
DEALLOCATE PREPARE stock_use_cost_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_stock_uses'
          AND COLUMN_NAME = 'cost'
    ),
    'SELECT 1',
    'ALTER TABLE pos_stock_uses ADD COLUMN `cost` decimal(18,3) DEFAULT NULL AFTER `occurred_at`'
);
PREPARE stock_use_cost_step FROM @sql;
EXECUTE stock_use_cost_step;
DEALLOCATE PREPARE stock_use_cost_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_stock_uses'
          AND COLUMN_NAME = 'cost_currency'
    ),
    'SELECT 1',
    'ALTER TABLE pos_stock_uses ADD COLUMN `cost_currency` char(3) CHARACTER SET ascii COLLATE ascii_bin DEFAULT NULL AFTER `cost`'
);
PREPARE stock_use_cost_step FROM @sql;
EXECUTE stock_use_cost_step;
DEALLOCATE PREPARE stock_use_cost_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_stock_uses'
          AND COLUMN_NAME = 'cost_state'
    ),
    'SELECT 1',
    'ALTER TABLE pos_stock_uses ADD COLUMN `cost_state` varchar(20) CHARACTER SET ascii COLLATE ascii_bin DEFAULT NULL AFTER `cost_currency`'
);
PREPARE stock_use_cost_step FROM @sql;
EXECUTE stock_use_cost_step;
DEALLOCATE PREPARE stock_use_cost_step;
