-- Modifier and combo lists filter by business, but both tables were only
-- indexed by owner.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_modifiers' AND INDEX_NAME = 'idx_pos_modifiers_business_group_name'
    ),
    'SELECT 1',
    'ALTER TABLE pos_modifiers ADD INDEX idx_pos_modifiers_business_group_name (business_id, group_name, name)'
);
PREPARE pos_catalog_idx_step FROM @sql;
EXECUTE pos_catalog_idx_step;
DEALLOCATE PREPARE pos_catalog_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_combos' AND INDEX_NAME = 'idx_pos_combos_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE pos_combos ADD INDEX idx_pos_combos_business_name (business_id, name)'
);
PREPARE pos_catalog_idx_step FROM @sql;
EXECUTE pos_catalog_idx_step;
DEALLOCATE PREPARE pos_catalog_idx_step;
