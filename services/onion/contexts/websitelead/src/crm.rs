//! Copies saved forms into the CRM of the Voxire workspace. The form row is
//! marked in the same transaction as the lead, so each form is copied once.

use crate::api::simple_email;
use chrono::{Duration, NaiveDateTime, Utc};
use onion_crm_sales::{
    domain::{digits, Lead},
    infrastructure::forms::{receive, Received, Submission},
};
use sqlx::{mysql::MySqlRow, FromRow, MySqlPool, Row};

pub const JOB_NAME: &str = "websitelead.copy_to_crm";
/// Sent every day by scripts/funnel-check.js in the voxire.com repository.
const PROBE_EMAIL: &str = "funnel-check@voxire.com";
const PROBE_TAG: &str = "[TEST]";

#[derive(Default)]
pub struct Copied {
    /// The workspace whose leads changed.
    pub business: Option<i64>,
    /// Leads the team should hear about.
    pub announce: Vec<Received>,
    pub failed: usize,
}

#[derive(Clone, Copy)]
enum Form {
    Lead,
    Newsletter,
}

impl Form {
    fn table(self) -> &'static str {
        match self {
            Self::Lead => "voxire_website_leads",
            Self::Newsletter => "voxire_newsletter_subscribers",
        }
    }
}

struct LeadRow {
    id: i64,
    name: String,
    email: String,
    phone: String,
    company: String,
    service: String,
    project: String,
    budget: String,
    source: String,
    received: NaiveDateTime,
}

struct SignupRow {
    email: String,
    source: String,
    post_title: String,
    language: String,
    received: NaiveDateTime,
}

impl FromRow<'_, MySqlRow> for LeadRow {
    fn from_row(row: &MySqlRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            email: row.try_get("email")?,
            phone: row.try_get("phone")?,
            company: row.try_get("company")?,
            service: row.try_get("service")?,
            project: row.try_get("project")?,
            budget: row.try_get("budget")?,
            source: row.try_get("source")?,
            received: row.try_get("received")?,
        })
    }
}

/// The address as typed, unless the CRM would refuse it.
pub(crate) fn usable_email(typed: &str) -> Option<&str> {
    Some(typed.trim()).filter(|email| simple_email(email) && !email.contains([',', ';']))
}

impl LeadRow {
    fn is_probe(&self) -> bool {
        self.email.trim().eq_ignore_ascii_case(PROBE_EMAIL) || self.project.contains(PROBE_TAG)
    }
    fn submission(self, now: NaiveDateTime) -> Submission {
        let email = usable_email(&self.email);
        // A short number would match unrelated leads.
        let phone = Some(self.phone.trim()).filter(|phone| digits(phone).len() >= 7);
        let contact = self.service == "contact";
        let title = if contact { "Contact" } else { "Quote" };
        let mut notes = format!("{title} form #{}", self.id);
        for (label, value) in [
            ("Service", if contact { "" } else { &self.service }),
            ("Budget", &self.budget),
            ("Heard about us", &self.source),
            // Kept as typed when the CRM cannot use it.
            ("Email", if email.is_none() { &self.email } else { "" }),
            ("Phone", if phone.is_none() { &self.phone } else { "" }),
        ] {
            if !value.trim().is_empty() {
                notes.push_str(&format!("\n{label}: {}", value.trim()));
            }
        }
        if !self.project.trim().is_empty() {
            notes.push_str(&format!("\n\n{}", self.project.trim()));
        }
        let mut words = self.name.split_whitespace();
        let mut first = words.next().unwrap_or_default().to_string();
        if first.is_empty() && self.company.trim().is_empty() {
            first = format!("Website form #{}", self.id);
        }
        Submission {
            lead: Lead {
                first,
                last: words.collect::<Vec<_>>().join(" "),
                email: email.unwrap_or_default().into(),
                phone: phone.unwrap_or_default().into(),
                company: self.company,
                source: "website".into(),
                notes: notes.clone(),
                ..Default::default()
            },
            nurture: false,
            activity: notes,
            received: self.received,
            fresh: is_fresh(self.received, now),
        }
    }
}

impl FromRow<'_, MySqlRow> for SignupRow {
    fn from_row(row: &MySqlRow) -> sqlx::Result<Self> {
        Ok(Self {
            email: row.try_get("email")?,
            source: row.try_get("source")?,
            post_title: row.try_get("post_title")?,
            language: row.try_get("language")?,
            received: row.try_get("received")?,
        })
    }
}

impl SignupRow {
    /// None when there is no address to reach the person at.
    fn submission(self, now: NaiveDateTime) -> Option<Submission> {
        let email = usable_email(&self.email)?.to_lowercase();
        let mut notes = format!("Newsletter signup ({})", self.source);
        if !self.post_title.is_empty() {
            notes.push_str(&format!("\nArticle: {}", self.post_title));
        }
        notes.push_str(&format!("\nLanguage: {}", self.language));
        Some(Submission {
            lead: Lead {
                first: email.clone(),
                email,
                source: "newsletter".into(),
                notes: notes.clone(),
                ..Default::default()
            },
            nurture: true,
            activity: notes,
            received: self.received,
            fresh: is_fresh(self.received, now),
        })
    }
}

fn is_fresh(received: NaiveDateTime, now: NaiveDateTime) -> bool {
    received > now - Duration::days(1)
}

enum Outcome {
    Skipped,
    Copied { lead: Received, announce: bool },
    NoWorkspace,
}

pub async fn run(pool: &MySqlPool) -> Result<Copied, String> {
    let mut copied = Copied::default();
    // Requests first: a signup never decides the status of someone who asked.
    for form in [Form::Lead, Form::Newsletter] {
        let due: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT id FROM {} WHERE crm_copied_at IS NULL ORDER BY id LIMIT 100",
            form.table()
        )))
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
        for id in due {
            match copy(pool, form, id).await {
                Ok(Outcome::Skipped) => {}
                Ok(Outcome::Copied { lead, announce }) => {
                    copied.business = Some(lead.business);
                    copied.announce.extend(announce.then_some(lead));
                }
                Ok(Outcome::NoWorkspace) => {
                    println!("{JOB_NAME}: no CRM workspace is configured");
                    return Ok(copied);
                }
                // One bad form must not hold back the others; it stays due.
                Err(error) => {
                    copied.failed += 1;
                    let code = error
                        .as_database_error()
                        .and_then(|e| e.code())
                        .unwrap_or_default();
                    eprintln!(
                        "{JOB_NAME}: could not copy {} id={id} code={code}",
                        form.table()
                    );
                }
            }
        }
    }
    Ok(copied)
}

async fn copy(pool: &MySqlPool, form: Form, id: i64) -> sqlx::Result<Outcome> {
    let now = Utc::now().naive_utc();
    let mut tx = pool.begin().await?;
    let submission = match form {
        Form::Lead => {
            let row = sqlx::query_as::<_, LeadRow>(
                "SELECT id, name, email, COALESCE(phone,'') AS phone, COALESCE(company,'') AS company, \
                 COALESCE(service,'') AS service, COALESCE(project,'') AS project, COALESCE(budget,'') AS budget, \
                 COALESCE(source,'') AS source, CAST(COALESCE(created_at, NOW()) AS DATETIME) AS received \
                 FROM voxire_website_leads WHERE id = ? FOR UPDATE",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            (!row.is_probe()).then(|| row.submission(now))
        }
        Form::Newsletter => {
            let row = sqlx::query_as::<_, SignupRow>(
                "SELECT email, source, COALESCE(post_title,'') AS post_title, language, \
                 CAST(COALESCE(created_at, NOW()) AS DATETIME) AS received \
                 FROM voxire_newsletter_subscribers WHERE id = ? FOR UPDATE",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            let submission = row.submission(now);
            if submission.is_none() {
                eprintln!("{JOB_NAME}: left out signup id={id}: not an email address");
            }
            submission
        }
    };
    let mut outcome = Outcome::Skipped;
    if let Some(submission) = submission {
        let announce = submission.fresh && !submission.nurture;
        let Some(lead) = receive(&mut tx, submission).await? else {
            return Ok(Outcome::NoWorkspace);
        };
        outcome = Outcome::Copied { lead, announce };
    }
    let lead = match &outcome {
        Outcome::Copied { lead, .. } => Some(lead.id),
        _ => None,
    };
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {} SET crm_copied_at = CURRENT_TIMESTAMP, crm_lead_id = ? WHERE id = ?",
        form.table()
    )))
    .bind(lead)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_addresses_is_not_an_address() {
        assert_eq!(usable_email(" rana@example.com "), Some("rana@example.com"));
        for typed in ["", "rana", "rana,k@example.com", "rana@example.com;k"] {
            assert_eq!(usable_email(typed), None, "{typed}");
        }
    }
}
