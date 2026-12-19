-- The register session a refund was paid out of. A refund used to be counted
-- against the session that took the sale, so refunding yesterday's sale at
-- another register today took the cash off the wrong drawer.
--
-- Safe to re-run: the column and index are added only when missing, and only
-- refunds still without a session are filled in. Every refund made before this
-- column existed was counted against its order's session, so that is what it
-- keeps; NULL means the same thing to the drawer queries.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_refunds' AND COLUMN_NAME = 'session_id'
    ),
    'SELECT 1',
    'ALTER TABLE pos_refunds ADD COLUMN session_id BIGINT DEFAULT NULL AFTER order_id'
);
PREPARE refund_session_step FROM @sql;
EXECUTE refund_session_step;
DEALLOCATE PREPARE refund_session_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_refunds' AND INDEX_NAME = 'idx_pos_refunds_business_session'
    ),
    'SELECT 1',
    'ALTER TABLE pos_refunds ADD INDEX idx_pos_refunds_business_session (business_id, session_id)'
);
PREPARE refund_session_step FROM @sql;
EXECUTE refund_session_step;
DEALLOCATE PREPARE refund_session_step;

UPDATE pos_refunds r
JOIN pos_orders o ON o.id = r.order_id AND o.business_id = r.business_id
SET r.session_id = o.session_id
WHERE r.session_id IS NULL
  AND o.session_id IS NOT NULL;
