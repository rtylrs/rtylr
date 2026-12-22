-- Supporting indexes for a business's openings, applications, careers page sections and
-- branding. These tables only had indexes starting with the owner or the opening.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'careers' AND INDEX_NAME = 'idx_careers_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE careers ADD INDEX idx_careers_business_created (business_id, created_at)'
);
PREPARE recruit_business_idx_step FROM @sql;
EXECUTE recruit_business_idx_step;
DEALLOCATE PREPARE recruit_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'careers_submissions' AND INDEX_NAME = 'idx_careers_submissions_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE careers_submissions ADD INDEX idx_careers_submissions_business_created (business_id, created_at)'
);
PREPARE recruit_business_idx_step FROM @sql;
EXECUTE recruit_business_idx_step;
DEALLOCATE PREPARE recruit_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'careers_submissions' AND INDEX_NAME = 'idx_careers_submissions_business_status_created'
    ),
    'SELECT 1',
    'ALTER TABLE careers_submissions ADD INDEX idx_careers_submissions_business_status_created (business_id, status, created_at)'
);
PREPARE recruit_business_idx_step FROM @sql;
EXECUTE recruit_business_idx_step;
DEALLOCATE PREPARE recruit_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'careers_sections' AND INDEX_NAME = 'idx_careers_sections_business_pos'
    ),
    'SELECT 1',
    'ALTER TABLE careers_sections ADD INDEX idx_careers_sections_business_pos (business_id, position)'
);
PREPARE recruit_business_idx_step FROM @sql;
EXECUTE recruit_business_idx_step;
DEALLOCATE PREPARE recruit_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'careers_customizations' AND INDEX_NAME = 'idx_careers_customizations_business'
    ),
    'SELECT 1',
    'ALTER TABLE careers_customizations ADD INDEX idx_careers_customizations_business (business_id)'
);
PREPARE recruit_business_idx_step FROM @sql;
EXECUTE recruit_business_idx_step;
DEALLOCATE PREPARE recruit_business_idx_step;
