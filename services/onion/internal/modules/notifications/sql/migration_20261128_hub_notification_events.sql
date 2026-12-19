-- Hub notifications become the one store every app writes to. Each row now
-- says which app and event it came from, who caused it, what record it is
-- about, and carries a dedupe key so a retried event is stored once per
-- recipient. Fresh databases get all of this from hub_notifications.sql, so
-- every step below is a no-op there, and a stopped run can be retried.

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'app'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN app varchar(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT ''hub'' AFTER user_id',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'event_type'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN event_type varchar(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT '''' AFTER app',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'actor_id'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN actor_id bigint DEFAULT NULL AFTER type',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'subject_type'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN subject_type varchar(32) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT '''' AFTER actor_id',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'subject_id'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN subject_id bigint DEFAULT NULL AFTER subject_type',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'subject_title'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN subject_title varchar(500) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '''' AFTER subject_id',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'context_label'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN context_label varchar(255) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT '''' AFTER subject_title',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'context_color'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN context_color varchar(20) CHARACTER SET ascii COLLATE ascii_bin NOT NULL DEFAULT '''' AFTER context_label',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND column_name = 'dedupe_key'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD COLUMN dedupe_key varchar(191) CHARACTER SET ascii COLLATE ascii_bin DEFAULT NULL AFTER context_color',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.statistics
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND index_name = 'uk_hub_notifications_recipient_dedupe'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD UNIQUE KEY uk_hub_notifications_recipient_dedupe (business_id, user_id, dedupe_key)',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;

SET @hub_notif_missing := (
    SELECT COUNT(*) = 0 FROM information_schema.statistics
    WHERE table_schema = DATABASE() AND table_name = 'hub_notifications' AND index_name = 'idx_hub_notifications_business_user_app_created'
);
SET @hub_notif_sql := IF(@hub_notif_missing,
    'ALTER TABLE hub_notifications ADD KEY idx_hub_notifications_business_user_app_created (business_id, user_id, app, created_at, id)',
    'SELECT 1');
PREPARE hub_notif_stmt FROM @hub_notif_sql;
EXECUTE hub_notif_stmt;
DEALLOCATE PREPARE hub_notif_stmt;
