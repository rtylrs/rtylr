-- Draft stock-take items represent uncounted rows as NULL counted_qty and
-- variance. The legacy/008_stock_take_count_presence.sql script was never
-- registered with the migration runner and ran UPDATE before ALTER, leaving
-- production columns NOT NULL. Alter them to nullable first, then clear legacy
-- draft zero defaults.
ALTER TABLE erp_stock_take_items
    MODIFY counted_qty DECIMAL(10,3) NULL DEFAULT NULL,
    MODIFY variance DECIMAL(10,3) NULL DEFAULT NULL;

UPDATE erp_stock_take_items i
JOIN erp_stock_takes t ON t.id = i.stock_take_id
SET i.counted_qty = NULL,
    i.variance = NULL
WHERE t.status = 'draft'
  AND (i.counted_qty IS NOT NULL OR i.variance IS NOT NULL);
