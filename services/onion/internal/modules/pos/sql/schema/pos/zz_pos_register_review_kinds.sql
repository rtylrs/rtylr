-- Says what a manager's decision is about, so decisions on records other than
-- Register entries can be kept here later without their ids getting mixed up.
-- Every row written before this, and every row a server from before this still
-- writes, is about a Register entry.
--
-- From here on a rejection takes the entry's money back and stores its amount
-- and currency. A rejection without an amount is from before and moved nothing.
--
-- One ALTER, so a stopped run leaves either all of it or none, and running it
-- again changes nothing.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_register_entry_reviews'
          AND COLUMN_NAME = 'entry_kind'
    ),
    'SELECT 1',
    'ALTER TABLE pos_register_entry_reviews
        ADD COLUMN `entry_kind` varchar(32) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT ''register_entry'' AFTER `business_id`,
        DROP INDEX `uq_pos_register_entry_reviews_version`,
        ADD UNIQUE KEY `uq_pos_register_entry_reviews_kind_version` (`business_id`,`entry_kind`,`entry_id`,`review_version`)'
);
PREPARE register_review_kind_step FROM @sql;
EXECUTE register_review_kind_step;
DEALLOCATE PREPARE register_review_kind_step;
