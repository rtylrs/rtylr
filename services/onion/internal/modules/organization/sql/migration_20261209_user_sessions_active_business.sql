-- Persist the active business selected in a sign-in session so token refresh
-- restores the switched business instead of falling back to the user's home
-- business. NULL keeps legacy behavior (home business). Additive and guarded,
-- so a stopped run can be safely retried.
SET @user_sessions_active_biz_exists := (
    SELECT COUNT(*) > 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'user_sessions'
      AND column_name = 'active_business_id'
);
SET @user_sessions_add_active_biz_sql := IF(
    @user_sessions_active_biz_exists,
    'SELECT 1',
    'ALTER TABLE user_sessions ADD COLUMN active_business_id bigint DEFAULT NULL AFTER user_id'
);
PREPARE user_sessions_add_active_biz FROM @user_sessions_add_active_biz_sql;
EXECUTE user_sessions_add_active_biz;
DEALLOCATE PREPARE user_sessions_add_active_biz;
