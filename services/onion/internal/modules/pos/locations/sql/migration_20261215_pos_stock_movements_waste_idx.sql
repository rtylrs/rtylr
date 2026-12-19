-- Supporting index for Register Insights legacy waste date-range queries
-- on pos_stock_movements filtered by business_id, type, and created_at.
--
-- Safe to re-run: added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_stock_movements' AND INDEX_NAME = 'idx_pos_stock_movements_business_type_created'
    ),
    'SELECT 1',
    'ALTER TABLE pos_stock_movements ADD INDEX idx_pos_stock_movements_business_type_created (business_id, type, created_at)'
);
PREPARE pos_stock_movements_waste_idx_step FROM @sql;
EXECUTE pos_stock_movements_waste_idx_step;
DEALLOCATE PREPARE pos_stock_movements_waste_idx_step;
