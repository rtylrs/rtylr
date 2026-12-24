-- Goods that arrive with a supplier payment or a delivery on account are kept
-- as item lines of the Register entry, numbered per entry so a retried entry
-- cannot add the same line twice. A line may name the purchase order line it
-- confirms. The supplier index serves a supplier's entries at the till.
--
-- Safe to re-run: the table and the index are created only when absent.

CREATE TABLE IF NOT EXISTS `pos_register_entry_items` (
  `id` bigint NOT NULL AUTO_INCREMENT,
  `business_id` bigint NOT NULL,
  `entry_id` bigint NOT NULL,
  `line_no` smallint NOT NULL,
  `product_id` bigint NOT NULL,
  `quantity` decimal(18,3) NOT NULL,
  `unit_cost` decimal(19,3) DEFAULT NULL,
  `purchase_order_item_id` bigint DEFAULT NULL,
  `created_at` timestamp NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uq_pos_register_entry_items_line` (`business_id`,`entry_id`,`line_no`),
  KEY `idx_pos_register_entry_items_product` (`business_id`,`product_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_cash_movements'
          AND INDEX_NAME = 'idx_pos_cash_movements_business_supplier'
    ),
    'SELECT 1',
    'ALTER TABLE pos_cash_movements ADD KEY `idx_pos_cash_movements_business_supplier` (`business_id`,`supplier_id`)'
);
PREPARE register_delivery_step FROM @sql;
EXECUTE register_delivery_step;
DEALLOCATE PREPARE register_delivery_step;
