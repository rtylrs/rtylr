-- A customer's newest loyalty transactions.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_loyalty_transactions' AND INDEX_NAME = 'idx_pos_loyalty_tx_business_customer_created'
    ),
    'SELECT 1',
    'ALTER TABLE pos_loyalty_transactions ADD INDEX idx_pos_loyalty_tx_business_customer_created (business_id, customer_id, created_at)'
);
PREPARE loyalty_history_idx_step FROM @sql;
EXECUTE loyalty_history_idx_step;
DEALLOCATE PREPARE loyalty_history_idx_step;
