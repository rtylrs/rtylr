-- Newest guest requests and reviews across all of a business's locations.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hub_menu_table_actions' AND INDEX_NAME = 'idx_hub_menu_table_actions_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE hub_menu_table_actions ADD INDEX idx_hub_menu_table_actions_business_created (business_id, created_at)'
);
PREPARE menu_recent_idx_step FROM @sql;
EXECUTE menu_recent_idx_step;
DEALLOCATE PREPARE menu_recent_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hub_menu_reviews' AND INDEX_NAME = 'idx_hub_menu_reviews_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE hub_menu_reviews ADD INDEX idx_hub_menu_reviews_business_created (business_id, created_at)'
);
PREPARE menu_recent_idx_step FROM @sql;
EXECUTE menu_recent_idx_step;
DEALLOCATE PREPARE menu_recent_idx_step;
