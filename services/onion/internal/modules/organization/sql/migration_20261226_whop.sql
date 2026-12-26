-- Existing installations only, once, before starting the new API.
-- Verify no legacy renewals remain. Keep historical IDs and events for audit.
ALTER TABLE plans ADD COLUMN whop_product_id varchar(100);
ALTER TABLE plan_region_prices ADD COLUMN whop_product_id varchar(100);
ALTER TABLE subscriptions ADD COLUMN whop_membership_id varchar(100), ADD COLUMN whop_user_id varchar(100);

CREATE TABLE IF NOT EXISTS whop_checkouts (
  token varchar(36) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
  business_id bigint NOT NULL,
  plan_id bigint NOT NULL,
  seats int NOT NULL,
  monthly_cents int NOT NULL,
  annual_cents int NOT NULL,
  variant_id varchar(100) CHARACTER SET ascii COLLATE ascii_bin NOT NULL UNIQUE,
  membership_id varchar(100) CHARACTER SET ascii COLLATE ascii_bin UNIQUE,
  last_update datetime(6),
  created_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  KEY whop_business (business_id)
) ENGINE=InnoDB;
