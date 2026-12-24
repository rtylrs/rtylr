-- Who last changed a draft's lines. Approval refuses that person, as it refuses the
-- creator, so editing someone else's draft does not let you approve your own lines.
--
-- Safe to re-run: the column is added only when absent.

SET SESSION lock_wait_timeout = 30;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_purchase_orders' AND COLUMN_NAME = 'last_edited_by'
    ),
    'SELECT 1',
    'ALTER TABLE erp_purchase_orders ADD COLUMN last_edited_by bigint NULL, ALGORITHM=INSTANT'
);
PREPARE po_last_edited_by_step FROM @sql;
EXECUTE po_last_edited_by_step;
DEALLOCATE PREPARE po_last_edited_by_step;
