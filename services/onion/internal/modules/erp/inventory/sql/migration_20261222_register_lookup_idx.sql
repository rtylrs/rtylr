-- Register catalog stock, branch inventory and a supplier's open purchase orders.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'stock_levels' AND INDEX_NAME = 'idx_stock_levels_business_product_location'
    ),
    'SELECT 1',
    'ALTER TABLE stock_levels ADD INDEX idx_stock_levels_business_product_location (business_id, product_id, location_id)'
);
PREPARE register_lookup_idx_step FROM @sql;
EXECUTE register_lookup_idx_step;
DEALLOCATE PREPARE register_lookup_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'erp_purchase_orders' AND INDEX_NAME = 'idx_erp_purchase_orders_business_supplier'
    ),
    'SELECT 1',
    'ALTER TABLE erp_purchase_orders ADD INDEX idx_erp_purchase_orders_business_supplier (business_id, supplier_id)'
);
PREPARE register_lookup_idx_step FROM @sql;
EXECUTE register_lookup_idx_step;
DEALLOCATE PREPARE register_lookup_idx_step;
