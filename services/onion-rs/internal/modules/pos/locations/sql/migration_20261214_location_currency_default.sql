-- A POS location's currency was never written by any API: the column only ever
-- held its 'USD' default, so every till counted in dollars even in a business
-- whose base currency is LBP or EUR, and the fallback to the business base
-- (sessions, Register entries) never ran. Clear the default so a location with
-- no currency of its own uses the business base, and stop new locations from
-- getting 'USD'.
--
-- Safe to re-run: both steps run only while the column default is still 'USD',
-- so a currency set on purpose after this migration is never cleared.

SET @pos_location_currency_needs_fix := EXISTS (
    SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
    WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_locations' AND COLUMN_NAME = 'currency'
      AND COLUMN_DEFAULT = 'USD'
);

SET @sql := IF(
    @pos_location_currency_needs_fix,
    'UPDATE pos_locations SET currency = NULL WHERE currency = ''USD''',
    'SELECT 1'
);
PREPARE pos_location_currency_step FROM @sql;
EXECUTE pos_location_currency_step;
DEALLOCATE PREPARE pos_location_currency_step;

SET @sql := IF(
    @pos_location_currency_needs_fix,
    'ALTER TABLE pos_locations ALTER COLUMN currency SET DEFAULT NULL',
    'SELECT 1'
);
PREPARE pos_location_currency_step FROM @sql;
EXECUTE pos_location_currency_step;
DEALLOCATE PREPARE pos_location_currency_step;
