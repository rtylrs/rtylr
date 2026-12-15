-- Supporting composite indexes for Register Insights cash out date-range queries
-- on pos_cash_movements filtered by business_id, optional branch_id, and
-- occurred_at (or created_at for legacy rows where occurred_at is NULL).
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements' AND INDEX_NAME = 'idx_pos_cash_movements_business_occurred'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD INDEX idx_pos_cash_movements_business_occurred (business_id, occurred_at)'
);
PREPARE pos_cash_movements_idx_step FROM @sql;
EXECUTE pos_cash_movements_idx_step;
DEALLOCATE PREPARE pos_cash_movements_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements' AND INDEX_NAME = 'idx_pos_cash_movements_business_branch_occurred'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD INDEX idx_pos_cash_movements_business_branch_occurred (business_id, branch_id, occurred_at)'
);
PREPARE pos_cash_movements_idx_step FROM @sql;
EXECUTE pos_cash_movements_idx_step;
DEALLOCATE PREPARE pos_cash_movements_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements' AND INDEX_NAME = 'idx_pos_cash_movements_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD INDEX idx_pos_cash_movements_business_created (business_id, created_at)'
);
PREPARE pos_cash_movements_idx_step FROM @sql;
EXECUTE pos_cash_movements_idx_step;
DEALLOCATE PREPARE pos_cash_movements_idx_step;
