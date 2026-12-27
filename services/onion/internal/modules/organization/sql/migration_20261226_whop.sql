-- Keep legacy provider IDs separate for reconciliation. Fresh installs already have these columns.

SET @missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'plans' AND column_name = 'whop_product_id'
);
SET @stmt := IF(@missing, 'ALTER TABLE plans ADD COLUMN whop_product_id varchar(100)', 'SELECT 1');
PREPARE whop_stmt FROM @stmt;
EXECUTE whop_stmt;
DEALLOCATE PREPARE whop_stmt;

SET @missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'plan_region_prices' AND column_name = 'whop_product_id'
);
SET @stmt := IF(@missing, 'ALTER TABLE plan_region_prices ADD COLUMN whop_product_id varchar(100)', 'SELECT 1');
PREPARE whop_stmt FROM @stmt;
EXECUTE whop_stmt;
DEALLOCATE PREPARE whop_stmt;

SET @missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'subscriptions' AND column_name = 'whop_membership_id'
);
SET @stmt := IF(@missing, 'ALTER TABLE subscriptions ADD COLUMN whop_membership_id varchar(100)', 'SELECT 1');
PREPARE whop_stmt FROM @stmt;
EXECUTE whop_stmt;
DEALLOCATE PREPARE whop_stmt;

SET @missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'subscriptions' AND column_name = 'whop_user_id'
);
SET @stmt := IF(@missing, 'ALTER TABLE subscriptions ADD COLUMN whop_user_id varchar(100)', 'SELECT 1');
PREPARE whop_stmt FROM @stmt;
EXECUTE whop_stmt;
DEALLOCATE PREPARE whop_stmt;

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

CREATE TABLE IF NOT EXISTS whop_seat_sync (
  membership_id varchar(100) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
  billed_seats int NOT NULL,
  revision bigint NOT NULL DEFAULT 0,
  pending_variant varchar(100) CHARACTER SET ascii COLLATE ascii_bin,
  pending_seats int,
  paused_at datetime,
  credit_seconds bigint NOT NULL DEFAULT 0,
  updated_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP
) ENGINE=InnoDB;

CREATE TABLE IF NOT EXISTS whop_pending_checkouts (
  business_id bigint PRIMARY KEY,
  token varchar(36) CHARACTER SET ascii COLLATE ascii_bin NOT NULL UNIQUE,
  plan_id bigint NOT NULL,
  seats int NOT NULL,
  yearly boolean NOT NULL,
  amount_cents bigint NOT NULL,
  purchase_url varchar(2048),
  created_at timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP
) ENGINE=InnoDB;

CREATE TABLE IF NOT EXISTS whop_annual_access (
  token varchar(36) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
  covered json NOT NULL
) ENGINE=InnoDB;

CREATE TABLE IF NOT EXISTS whop_seat_orders (
  token varchar(36) CHARACTER SET ascii COLLATE ascii_bin PRIMARY KEY,
  membership_id varchar(100) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
  revision bigint NOT NULL,
  target int NOT NULL,
  amount_cents bigint NOT NULL,
  period_end datetime(6) NOT NULL,
  variant_id varchar(100) CHARACTER SET ascii COLLATE ascii_bin NOT NULL UNIQUE,
  purchase_url varchar(2048) NOT NULL,
  payment_id varchar(100) CHARACTER SET ascii COLLATE ascii_bin UNIQUE,
  UNIQUE KEY seat_revision (membership_id,revision)
) ENGINE=InnoDB;
