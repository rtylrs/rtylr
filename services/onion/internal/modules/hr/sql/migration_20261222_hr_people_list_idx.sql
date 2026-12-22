-- Supporting indexes for a business's documents, equipment, training, one-on-ones and
-- performance reviews. Several of these tables had no index starting with the business.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_documents' AND INDEX_NAME = 'idx_hr_documents_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE hr_documents ADD INDEX idx_hr_documents_business_created (business_id, created_at)'
);
PREPARE hr_people_list_idx_step FROM @sql;
EXECUTE hr_people_list_idx_step;
DEALLOCATE PREPARE hr_people_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_employee_documents' AND INDEX_NAME = 'idx_hr_employee_documents_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE hr_employee_documents ADD INDEX idx_hr_employee_documents_business_created (business_id, created_at)'
);
PREPARE hr_people_list_idx_step FROM @sql;
EXECUTE hr_people_list_idx_step;
DEALLOCATE PREPARE hr_people_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_employee_documents' AND INDEX_NAME = 'idx_hr_employee_documents_business_employee_created'
    ),
    'SELECT 1',
    'ALTER TABLE hr_employee_documents ADD INDEX idx_hr_employee_documents_business_employee_created (business_id, employee_id, created_at)'
);
PREPARE hr_people_list_idx_step FROM @sql;
EXECUTE hr_people_list_idx_step;
DEALLOCATE PREPARE hr_people_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_employee_documents' AND INDEX_NAME = 'idx_hr_employee_documents_business_expiry'
    ),
    'SELECT 1',
    'ALTER TABLE hr_employee_documents ADD INDEX idx_hr_employee_documents_business_expiry (business_id, expiry_date)'
);
PREPARE hr_people_list_idx_step FROM @sql;
EXECUTE hr_people_list_idx_step;
DEALLOCATE PREPARE hr_people_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_equipment_requests' AND INDEX_NAME = 'idx_hr_equipment_requests_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE hr_equipment_requests ADD INDEX idx_hr_equipment_requests_business_created (business_id, created_at)'
);
PREPARE hr_people_list_idx_step FROM @sql;
EXECUTE hr_people_list_idx_step;
DEALLOCATE PREPARE hr_people_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_equipment_requests' AND INDEX_NAME = 'idx_hr_equipment_requests_business_employee_created'
    ),
    'SELECT 1',
    'ALTER TABLE hr_equipment_requests ADD INDEX idx_hr_equipment_requests_business_employee_created (business_id, employee_id, created_at)'
);
PREPARE hr_people_list_idx_step FROM @sql;
EXECUTE hr_people_list_idx_step;
DEALLOCATE PREPARE hr_people_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_assets' AND INDEX_NAME = 'idx_hr_assets_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE hr_assets ADD INDEX idx_hr_assets_business_name (business_id, name)'
);
PREPARE hr_people_list_idx_step FROM @sql;
EXECUTE hr_people_list_idx_step;
DEALLOCATE PREPARE hr_people_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_training_courses' AND INDEX_NAME = 'idx_hr_training_courses_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE hr_training_courses ADD INDEX idx_hr_training_courses_business_name (business_id, name)'
);
PREPARE hr_people_list_idx_step FROM @sql;
EXECUTE hr_people_list_idx_step;
DEALLOCATE PREPARE hr_people_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_one_on_ones' AND INDEX_NAME = 'idx_hr_one_on_ones_business_scheduled'
    ),
    'SELECT 1',
    'ALTER TABLE hr_one_on_ones ADD INDEX idx_hr_one_on_ones_business_scheduled (business_id, scheduled_at)'
);
PREPARE hr_people_list_idx_step FROM @sql;
EXECUTE hr_people_list_idx_step;
DEALLOCATE PREPARE hr_people_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_performance_reviews' AND INDEX_NAME = 'idx_hr_performance_reviews_business_cycle_created'
    ),
    'SELECT 1',
    'ALTER TABLE hr_performance_reviews ADD INDEX idx_hr_performance_reviews_business_cycle_created (business_id, review_cycle_id, created_at)'
);
PREPARE hr_people_list_idx_step FROM @sql;
EXECUTE hr_people_list_idx_step;
DEALLOCATE PREPARE hr_people_list_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'hr_performance_review_goals' AND INDEX_NAME = 'idx_hr_performance_goals_business_created'
    ),
    'SELECT 1',
    'ALTER TABLE hr_performance_review_goals ADD INDEX idx_hr_performance_goals_business_created (business_id, created_at)'
);
PREPARE hr_people_list_idx_step FROM @sql;
EXECUTE hr_people_list_idx_step;
DEALLOCATE PREPARE hr_people_list_idx_step;
