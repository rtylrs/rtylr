//! Team alerts for saved leads. The lead row carries the request; this job
//! turns it into one queued email per team address and keeps the outcome.

mod email;

use crate::api::simple_email;
use onion_platform::email::queue::{self, Message};
use sqlx::MySqlPool;

pub const JOB_NAME: &str = "websitelead.notify_leads";

const TEAM: [&str; 4] = [
    "info@voxire.com",
    "sales@voxire.com",
    "mohamad.homsi@voxire.com",
    "amounehabed@gmail.com",
];

#[derive(Default)]
pub(crate) struct Lead {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub company: String,
    pub service: String,
    pub project: String,
    pub budget: String,
    pub source: String,
    pub received: String,
}

type LeadRow = (
    i64,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
);

impl From<LeadRow> for Lead {
    fn from(row: LeadRow) -> Self {
        let (id, name, email, phone, company, service, project, budget, source, received) = row;
        Self {
            id,
            name,
            email,
            phone,
            company,
            service,
            project,
            budget,
            source,
            received,
        }
    }
}

/// Team addresses from LEAD_NOTIFY_EMAILS. Only voxire.com and the addresses
/// in `TEAM` are accepted, so a wrong setting cannot mail a visitor. `TEAM` is
/// used when nothing valid is left.
pub fn recipients(raw: &str) -> Vec<String> {
    let mut team: Vec<String> = Vec::new();
    for address in raw.split(',').map(|part| part.trim().to_ascii_lowercase()) {
        if address.is_empty() || team.contains(&address) {
            continue;
        }
        let allowed = TEAM.contains(&address.as_str())
            || (simple_email(&address) && address.ends_with("@voxire.com"));
        if allowed {
            team.push(address);
        } else {
            eprintln!("{JOB_NAME}: ignored a LEAD_NOTIFY_EMAILS entry outside the team");
        }
    }
    if team.is_empty() {
        team = TEAM.map(String::from).to_vec();
    }
    team
}

pub async fn run(pool: &MySqlPool, team: &[String]) -> Result<(), String> {
    let queued = queue_requested(pool, team).await;
    record_outcomes(pool).await.map_err(|e| e.to_string())?;
    let requeued = requeue_failed(pool).await.map_err(|e| e.to_string())?;
    report(pool, requeued).await.map_err(|e| e.to_string())?;
    queued
}

async fn queue_requested(pool: &MySqlPool, team: &[String]) -> Result<(), String> {
    let rows = sqlx::query_as::<_, LeadRow>(
        "SELECT l.id, l.name, l.email, COALESCE(l.phone,'') AS phone, COALESCE(l.company,'') AS company, \
         COALESCE(l.service,'') AS service, COALESCE(l.project,'') AS project, COALESCE(l.budget,'') AS budget, \
         COALESCE(l.source,'') AS source, \
         COALESCE(DATE_FORMAT(l.created_at,'%e %b %Y, %H:%i UTC'),'') AS received \
         FROM voxire_website_leads l WHERE l.notify_requested_at IS NOT NULL \
         AND NOT EXISTS (SELECT 1 FROM voxire_lead_notifications n WHERE n.lead_id = l.id) \
         ORDER BY l.id LIMIT 100",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    let mut failed = 0;
    for lead in rows.into_iter().map(Lead::from) {
        // One bad lead must not hold back the others; it stays due next minute.
        if let Err(error) = queue_lead(pool, &lead, team).await {
            failed += 1;
            let code = error
                .as_database_error()
                .and_then(|e| e.code())
                .unwrap_or_default();
            eprintln!(
                "{JOB_NAME}: could not queue lead_id={} code={code}",
                lead.id
            );
        }
    }
    if failed > 0 {
        return Err(format!("{failed} lead alert(s) could not be queued"));
    }
    Ok(())
}

async fn queue_lead(pool: &MySqlPool, lead: &Lead, team: &[String]) -> sqlx::Result<()> {
    let (subject, html) = email::render(lead);
    let messages: Vec<Message> = team
        .iter()
        .map(|to| Message {
            to: to.clone(),
            subject: subject.clone(),
            html: html.clone(),
            from: "Voxire Leads <noreply@voxire.com>".into(),
            // A malformed address would make the provider reject the alert.
            reply_to: Some(lead.email.trim())
                .filter(|address| simple_email(address))
                .unwrap_or_default()
                .into(),
            priority: 5,
            dedupe_key: format!("website_lead:{}:{to}", lead.id)
                .chars()
                .take(191)
                .collect(),
            ..Default::default()
        })
        .collect();
    let mut tx = pool.begin().await?;
    for message in &messages {
        sqlx::query("INSERT INTO voxire_lead_notifications (lead_id, recipient, dedupe_key) VALUES (?, ?, ?)")
            .bind(lead.id)
            .bind(&message.to)
            .bind(&message.dedupe_key)
            .execute(&mut *tx)
            .await?;
    }
    queue::enqueue_all(&mut *tx, &messages).await?;
    tx.commit().await
}

async fn record_outcomes(pool: &MySqlPool) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE voxire_lead_notifications n JOIN email_jobs j \
         ON j.dedupe_key = n.dedupe_key COLLATE utf8mb4_0900_ai_ci \
         SET n.accepted_at = j.sent_at, n.provider_message_id = j.provider_message_id, \
         n.last_error = IF(j.status='sent', NULL, LEFT(j.last_error, 255)), \
         n.status = CASE j.status WHEN 'sent' THEN 'accepted' WHEN 'failed' THEN 'failed' ELSE 'queued' END \
         WHERE n.status <> 'accepted'",
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Tries failed alerts again while the provider still remembers their
/// idempotency key (24 hours). After that a repeat could reach the team twice,
/// so the alert stays failed until someone looks at it.
async fn requeue_failed(pool: &MySqlPool) -> sqlx::Result<u64> {
    Ok(sqlx::query(
        "UPDATE email_jobs j JOIN voxire_lead_notifications n ON j.dedupe_key = n.dedupe_key COLLATE utf8mb4_0900_ai_ci \
         SET j.status = 'pending', j.attempts = 0, j.job_id = NULL, j.scheduled_at = NOW(), n.status = 'queued' \
         WHERE n.status = 'failed' AND j.status = 'failed' \
         AND j.created_at > NOW() - INTERVAL 23 HOUR AND j.updated_at < NOW() - INTERVAL 15 MINUTE",
    )
    .execute(pool)
    .await?
    .rows_affected()
        / 2)
}

/// Prints one line per run for log alarms. `unrequested` counts leads saved
/// without an alert request after alerts went live: an older API is serving.
async fn report(pool: &MySqlPool, requeued: u64) -> sqlx::Result<()> {
    let late: Vec<(i64,)> = sqlx::query_as(
        "SELECT l.id FROM voxire_website_leads l WHERE l.notify_requested_at < NOW() - INTERVAL 10 MINUTE \
         AND (NOT EXISTS (SELECT 1 FROM voxire_lead_notifications n WHERE n.lead_id = l.id) \
         OR EXISTS (SELECT 1 FROM voxire_lead_notifications n WHERE n.lead_id = l.id AND n.status <> 'accepted')) \
         ORDER BY l.id DESC LIMIT 50",
    )
    .fetch_all(pool)
    .await?;
    let failed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM voxire_lead_notifications WHERE status = 'failed'",
    )
    .fetch_one(pool)
    .await?;
    let unrequested: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM voxire_website_leads WHERE notify_requested_at IS NULL AND id > \
         (SELECT MIN(id) FROM voxire_website_leads WHERE notify_requested_at <= created_at + INTERVAL 1 MINUTE)",
    )
    .fetch_one(pool)
    .await?;
    println!(
        "{JOB_NAME}: heartbeat late={} failed={failed} unrequested={unrequested} requeued={requeued}",
        late.len()
    );
    for (id,) in late {
        eprintln!("{JOB_NAME}: lead_id={id} saved but not notified");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_team_addresses_are_ever_recipients() {
        assert_eq!(recipients(""), TEAM);
        assert_eq!(
            recipients(" Info@voxire.com,info@voxire.com, AMOUNEHABED@gmail.com"),
            ["info@voxire.com", "amounehabed@gmail.com"]
        );
        assert_eq!(
            recipients("visitor@example.com,x@voxire.com.evil.test,a b@voxire.com"),
            TEAM
        );
    }
}
