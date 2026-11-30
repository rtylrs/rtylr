-- An invoice remembers who created it, so that person hears when it is paid
-- or overdue, and which overdue notice it last sent (1 the day after the due
-- date, 2 a week after, 3 a month after). Existing invoices keep no creator;
-- their notices go to the people who manage invoices. Fresh databases get the
-- columns from finance/schema.sql, so each step below is a no-op there, and a
-- stopped run can be retried.

SET @invoice_created_by_missing := (
    SELECT COUNT(*) = 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'finance_invoices'
      AND column_name = 'created_by'
);
SET @invoice_created_by_sql := IF(
    @invoice_created_by_missing,
    'ALTER TABLE finance_invoices ADD COLUMN created_by bigint DEFAULT NULL AFTER project_id',
    'SELECT 1'
);
PREPARE invoice_created_by_stmt FROM @invoice_created_by_sql;
EXECUTE invoice_created_by_stmt;
DEALLOCATE PREPARE invoice_created_by_stmt;

SET @invoice_overdue_stage_missing := (
    SELECT COUNT(*) = 0
    FROM information_schema.columns
    WHERE table_schema = DATABASE()
      AND table_name = 'finance_invoices'
      AND column_name = 'overdue_notice_stage'
);
SET @invoice_overdue_stage_sql := IF(
    @invoice_overdue_stage_missing,
    'ALTER TABLE finance_invoices ADD COLUMN overdue_notice_stage tinyint NOT NULL DEFAULT ''0'' AFTER created_by',
    'SELECT 1'
);
PREPARE invoice_overdue_stage_stmt FROM @invoice_overdue_stage_sql;
EXECUTE invoice_overdue_stage_stmt;
DEALLOCATE PREPARE invoice_overdue_stage_stmt;
