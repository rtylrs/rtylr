-- The integrations list filters by business, but the table was only indexed by
-- owner.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hub_integrations' AND INDEX_NAME = 'idx_hub_integrations_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE hub_integrations ADD INDEX idx_hub_integrations_business_created (business_id, created_at)'
);
PREPARE integrations_idx_step FROM @sql;
EXECUTE integrations_idx_step;
DEALLOCATE PREPARE integrations_idx_step;
