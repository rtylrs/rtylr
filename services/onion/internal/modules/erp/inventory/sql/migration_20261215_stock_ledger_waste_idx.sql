-- Supporting indexes for Register Insights waste cost queries on stock_ledger
-- and historical inventory_cost_layers lookups.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'stock_ledger' AND INDEX_NAME = 'idx_stock_ledger_business_type_created'
    ),
    'SELECT 1',
    'ALTER TABLE stock_ledger ADD INDEX idx_stock_ledger_business_type_created (business_id, entry_type, created_at)'
);
PREPARE stock_ledger_waste_idx_step FROM @sql;
EXECUTE stock_ledger_waste_idx_step;
DEALLOCATE PREPARE stock_ledger_waste_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'inventory_cost_layers' AND INDEX_NAME = 'idx_cost_layers_business_product_loc_received'
    ),
    'SELECT 1',
    'ALTER TABLE inventory_cost_layers ADD INDEX idx_cost_layers_business_product_loc_received (business_id, product_id, location_id, received_at)'
);
PREPARE stock_ledger_waste_idx_step FROM @sql;
EXECUTE stock_ledger_waste_idx_step;
DEALLOCATE PREPARE stock_ledger_waste_idx_step;
