SET @hr_week_sql = IF(
    EXISTS(SELECT 1 FROM information_schema.columns
           WHERE table_schema = DATABASE() AND table_name = 'hr_company_config'
             AND column_name = 'work_week_start'),
    'SELECT 1',
    'ALTER TABLE hr_company_config ADD COLUMN work_week_start VARCHAR(9) NOT NULL DEFAULT ''Monday'''
);
PREPARE hr_week_stmt FROM @hr_week_sql;
EXECUTE hr_week_stmt;
DEALLOCATE PREPARE hr_week_stmt;
