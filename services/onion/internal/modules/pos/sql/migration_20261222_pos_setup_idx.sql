-- Gift card lists and manager PIN lookups filter by business, but both tables
-- were only indexed by owner. Without this, changing one PIN also locks the PINs
-- of every other business.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_gift_cards' AND INDEX_NAME = 'idx_pos_gift_cards_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE pos_gift_cards ADD INDEX idx_pos_gift_cards_business_created (business_id, created_at)'
);
PREPARE pos_setup_idx_step FROM @sql;
EXECUTE pos_setup_idx_step;
DEALLOCATE PREPARE pos_setup_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_manager_pins' AND INDEX_NAME = 'idx_pos_manager_pins_business_staff'
    ),
    'SELECT 1',
    'ALTER TABLE pos_manager_pins ADD INDEX idx_pos_manager_pins_business_staff (business_id, staff_id)'
);
PREPARE pos_setup_idx_step FROM @sql;
EXECUTE pos_setup_idx_step;
DEALLOCATE PREPARE pos_setup_idx_step;
