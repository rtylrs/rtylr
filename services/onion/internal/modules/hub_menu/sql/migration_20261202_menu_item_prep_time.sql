-- How long an item takes to prepare, per location with location 0 as the
-- default. Feeds the order ready-time estimate. Guarded so a stopped run can be
-- retried.

SET @hub_menu_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_menu_branch_items' AND column_name = 'prep_minutes'
);
SET @hub_menu_sql := IF(@hub_menu_col_exists, 'SELECT 1',
    'ALTER TABLE hub_menu_branch_items ADD COLUMN prep_minutes smallint NULL DEFAULT NULL AFTER upsell_item_ids');
PREPARE hub_menu_stmt FROM @hub_menu_sql;
EXECUTE hub_menu_stmt;
DEALLOCATE PREPARE hub_menu_stmt;
