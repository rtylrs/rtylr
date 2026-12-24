-- A paid order can complete inventory processing without any ledger movements.
CREATE TABLE IF NOT EXISTS stock_pos_sales (
  business_id BIGINT NOT NULL,
  order_id BIGINT NOT NULL,
  PRIMARY KEY (business_id, order_id)
) ENGINE=InnoDB;
