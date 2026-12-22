-- The role history page counts and pages audit events for one role, and only the
-- business was indexed, so it read the business's whole audit log.
--
-- Safe to re-run: the index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'authorization_audit_events' AND INDEX_NAME = 'idx_auth_audit_role'
    ),
    'SELECT 1',
    'ALTER TABLE authorization_audit_events ADD INDEX idx_auth_audit_role (business_id, role_id)'
);
PREPARE role_audit_idx_step FROM @sql;
EXECUTE role_audit_idx_step;
DEALLOCATE PREPARE role_audit_idx_step;
