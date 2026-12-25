-- Website forms are copied into the CRM by the worker job
-- websitelead.copy_to_crm. crm_copied_at is NULL until a form is handled;
-- crm_lead_id stays NULL when it was left out on purpose, like a daily check.
-- Every step is a no-op when already applied, so a stopped run can be retried.

SET @crm_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'voxire_website_leads' AND column_name = 'crm_copied_at') = 0,
    'ALTER TABLE voxire_website_leads ADD COLUMN crm_copied_at timestamp NULL DEFAULT NULL', 'SELECT 1');
PREPARE crm_stmt FROM @crm_sql;
EXECUTE crm_stmt;
DEALLOCATE PREPARE crm_stmt;

SET @crm_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'voxire_website_leads' AND column_name = 'crm_lead_id') = 0,
    'ALTER TABLE voxire_website_leads ADD COLUMN crm_lead_id bigint NULL DEFAULT NULL', 'SELECT 1');
PREPARE crm_stmt FROM @crm_sql;
EXECUTE crm_stmt;
DEALLOCATE PREPARE crm_stmt;

SET @crm_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'voxire_newsletter_subscribers' AND column_name = 'crm_copied_at') = 0,
    'ALTER TABLE voxire_newsletter_subscribers ADD COLUMN crm_copied_at timestamp NULL DEFAULT NULL', 'SELECT 1');
PREPARE crm_stmt FROM @crm_sql;
EXECUTE crm_stmt;
DEALLOCATE PREPARE crm_stmt;

SET @crm_sql := IF((SELECT COUNT(*) FROM information_schema.columns
    WHERE table_schema = DATABASE() AND table_name = 'voxire_newsletter_subscribers' AND column_name = 'crm_lead_id') = 0,
    'ALTER TABLE voxire_newsletter_subscribers ADD COLUMN crm_lead_id bigint NULL DEFAULT NULL', 'SELECT 1');
PREPARE crm_stmt FROM @crm_sql;
EXECUTE crm_stmt;
DEALLOCATE PREPARE crm_stmt;

-- Reviewed as vendor or scam pitches, not buyers.
UPDATE voxire_website_leads SET crm_copied_at = CURRENT_TIMESTAMP
WHERE id IN (3, 21, 42) AND crm_copied_at IS NULL;
