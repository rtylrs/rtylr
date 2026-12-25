-- Existing businesses keep 30 days until a manager chooses different terms.
SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.COLUMNS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'pos_business_settings'
          AND COLUMN_NAME = 'tab_term_days'
    ),
    'SELECT 1',
    'ALTER TABLE pos_business_settings ADD COLUMN tab_term_days SMALLINT UNSIGNED NULL, ADD CONSTRAINT chk_pos_tab_term_days CHECK (tab_term_days <= 365)'
);
PREPARE tab_terms_step FROM @sql;
EXECUTE tab_terms_step;
DEALLOCATE PREPARE tab_terms_step;
