-- Tickets that follow a POS order (menu checkout or counter), and the venue
-- settings for them. Every step is guarded so a stopped run can be retried.

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_settings' AND column_name = 'menu_orders'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    "ALTER TABLE pager_settings ADD COLUMN menu_orders tinyint(1) NOT NULL DEFAULT '1' AFTER ringtone");
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_settings' AND column_name = 'menu_order_types'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    "ALTER TABLE pager_settings ADD COLUMN menu_order_types varchar(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT 'self_service,pickup' AFTER menu_orders");
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_settings' AND column_name = 'counter_orders'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    "ALTER TABLE pager_settings ADD COLUMN counter_orders tinyint(1) NOT NULL DEFAULT '1' AFTER menu_order_types");
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_settings' AND column_name = 'orders_per_15min'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    "ALTER TABLE pager_settings ADD COLUMN orders_per_15min smallint NOT NULL DEFAULT '0' AFTER counter_orders");
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_settings' AND column_name = 'busy_extra_minutes'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    "ALTER TABLE pager_settings ADD COLUMN busy_extra_minutes smallint NOT NULL DEFAULT '0' AFTER orders_per_15min");
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_settings' AND column_name = 'busy_until'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    'ALTER TABLE pager_settings ADD COLUMN busy_until timestamp NULL DEFAULT NULL AFTER busy_extra_minutes');
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_tickets' AND column_name = 'pos_order_id'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    'ALTER TABLE pager_tickets ADD COLUMN pos_order_id bigint DEFAULT NULL AFTER phone_seen_at');
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_tickets' AND column_name = 'order_status'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    'ALTER TABLE pager_tickets ADD COLUMN order_status varchar(16) CHARACTER SET ascii COLLATE ascii_bin DEFAULT NULL AFTER pos_order_id');
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_tickets' AND column_name = 'fulfillment'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    'ALTER TABLE pager_tickets ADD COLUMN fulfillment varchar(16) CHARACTER SET ascii COLLATE ascii_bin DEFAULT NULL AFTER order_status');
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_tickets' AND column_name = 'alert_at'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    'ALTER TABLE pager_tickets ADD COLUMN alert_at timestamp(3) NULL DEFAULT NULL AFTER fulfillment');
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_tickets' AND column_name = 'accepted_at'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    'ALTER TABLE pager_tickets ADD COLUMN accepted_at timestamp(3) NULL DEFAULT NULL AFTER alert_at');
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_col_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'pager_tickets' AND column_name = 'cancel_reason'
);
SET @pager_sql := IF(@pager_col_exists, 'SELECT 1',
    'ALTER TABLE pager_tickets ADD COLUMN cancel_reason varchar(120) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL AFTER accepted_at');
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;

SET @pager_idx_exists := (
    SELECT COUNT(*) > 0 FROM information_schema.statistics
    WHERE table_schema = DATABASE() AND table_name = 'pager_tickets' AND index_name = 'uk_pager_tickets_order'
);
SET @pager_sql := IF(@pager_idx_exists, 'SELECT 1',
    'ALTER TABLE pager_tickets ADD UNIQUE KEY uk_pager_tickets_order (business_id, pos_order_id)');
PREPARE pager_stmt FROM @pager_sql;
EXECUTE pager_stmt;
DEALLOCATE PREPARE pager_stmt;
