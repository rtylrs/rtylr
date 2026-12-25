-- websitelead.copy_to_crm looks for forms that are not copied yet every minute.
-- Every step is a no-op when already applied, so a stopped run can be retried.

SET @crm_sql := IF((SELECT COUNT(*) FROM information_schema.statistics
    WHERE table_schema = DATABASE() AND table_name = 'voxire_website_leads' AND index_name = 'idx_website_leads_crm_due') = 0,
    'ALTER TABLE voxire_website_leads ADD KEY idx_website_leads_crm_due (crm_copied_at, id)', 'SELECT 1');
PREPARE crm_stmt FROM @crm_sql;
EXECUTE crm_stmt;
DEALLOCATE PREPARE crm_stmt;

SET @crm_sql := IF((SELECT COUNT(*) FROM information_schema.statistics
    WHERE table_schema = DATABASE() AND table_name = 'voxire_newsletter_subscribers' AND index_name = 'idx_newsletter_crm_due') = 0,
    'ALTER TABLE voxire_newsletter_subscribers ADD KEY idx_newsletter_crm_due (crm_copied_at, id)', 'SELECT 1');
PREPARE crm_stmt FROM @crm_sql;
EXECUTE crm_stmt;
DEALLOCATE PREPARE crm_stmt;

-- Forms copied before this logged an activity on a known lead without dating
-- the lead, which left it under "Never contacted".
UPDATE crm_leads l
JOIN (
    SELECT t.business_id, t.lead_id, MAX(t.occurred_at) AS last_at
    FROM (
        SELECT crm_lead_id AS id FROM voxire_website_leads WHERE crm_lead_id IS NOT NULL
        UNION SELECT crm_lead_id FROM voxire_newsletter_subscribers WHERE crm_lead_id IS NOT NULL
    ) f
    JOIN crm_touchpoints t ON t.lead_id = f.id
    GROUP BY t.business_id, t.lead_id
) a ON a.business_id = l.business_id AND a.lead_id = l.id
SET l.last_activity_at = a.last_at, l.updated_at = l.updated_at
WHERE l.last_activity_at IS NULL OR l.last_activity_at < a.last_at;
