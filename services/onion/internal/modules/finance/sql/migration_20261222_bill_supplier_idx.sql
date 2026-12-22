-- A supplier's open bills at the register filter by business and supplier.
--
-- Safe to re-run: the index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'finance_bills' AND INDEX_NAME = 'idx_finance_bills_business_supplier'
    ),
    'SELECT 1',
    'ALTER TABLE finance_bills ADD INDEX idx_finance_bills_business_supplier (business_id, supplier_id)'
);
PREPARE bill_supplier_idx_step FROM @sql;
EXECUTE bill_supplier_idx_step;
DEALLOCATE PREPARE bill_supplier_idx_step;
