use super::push::{PushStore, Update};
use crate::domain::{
    delivery::{localized, Notice},
    email::render,
    schedule::{digest_due, hold_until},
    Recipient,
};
use chrono::{DateTime, TimeDelta, Utc};
use onion_platform::{
    config::{env_or_default, DEFAULT_API_URL, HUB_APP_URL},
    email::queue::Message,
};
use std::collections::HashSet;
use voxie_contracts::contracts::hub::notification::v1::types::DeliverySettings;

pub struct Target {
    pub recipient: Recipient,
    pub settings: DeliverySettings,
    pub last: Option<DateTime<Utc>>,
}
#[async_trait::async_trait]
pub trait MailStore: PushStore {
    async fn pending(&self, now: DateTime<Utc>) -> sqlx::Result<Vec<Notice>>;
    async fn targets(&self, offset: i64) -> sqlx::Result<Vec<Target>>;
    async fn summary(&self, r: Recipient, since: DateTime<Utc>) -> sqlx::Result<Vec<Notice>>;
    async fn summarized(&self, r: Recipient, now: DateTime<Utc>) -> sqlx::Result<()>;
    async fn mark(&self, r: Recipient, rows: &[&Notice], change: Update) -> sqlx::Result<u64>;
    async fn address(&self, r: Recipient) -> sqlx::Result<Option<(String, String)>>;
    async fn token(&self, r: Recipient, event: &str) -> sqlx::Result<String>;
    async fn queue(&self, msg: &Message) -> sqlx::Result<()>;
}
pub async fn instant(store: &impl MailStore, now: DateTime<Utc>) -> Result<(), String> {
    let rows = store.pending(now).await.map_err(|e| e.to_string())?;
    for group in rows.chunk_by(|a, b| a.business == b.business && a.user == b.user) {
        let r = Recipient {
            business: group[0].business,
            user: group[0].user,
        };
        if let Err(e) = send_group(store, r, group, now).await {
            eprintln!("notifications: instant email failed: {e}")
        }
    }
    Ok(())
}
async fn send_group(
    store: &impl MailStore,
    r: Recipient,
    rows: &[Notice],
    now: DateTime<Utc>,
) -> sqlx::Result<()> {
    let settings = store.delivery(r).await?;
    if settings.email_mode == "digest" {
        store
            .mark(r, &rows.iter().collect::<Vec<_>>(), Update::Drop)
            .await?;
        return Ok(());
    }
    let until = hold_until(&settings, now);
    let (held, ready): (Vec<_>, Vec<_>) = rows
        .iter()
        .partition(|row| until > now && !row.breakthrough);
    store.mark(r, &held, Update::Defer(until)).await?;
    let (done, live): (Vec<_>, Vec<_>) = ready.into_iter().partition(|row| row.handled);
    store.mark(r, &done, Update::Drop).await?;
    send(store, r, &live, now, false).await
}
pub async fn summaries(store: &impl MailStore, now: DateTime<Utc>) -> Result<(), String> {
    let mut offset = 0;
    loop {
        let targets = store.targets(offset).await.map_err(|e| e.to_string())?;
        let count = targets.len();
        for target in targets {
            if let Err(e) = summarize(store, target, now).await {
                eprintln!("notifications: digest failed: {e}")
            }
        }
        if count < 200 {
            return Ok(());
        }
        offset += 200;
    }
}
async fn summarize(store: &impl MailStore, target: Target, now: DateTime<Utc>) -> sqlx::Result<()> {
    let Target {
        recipient: r,
        settings,
        last,
    } = target;
    if digest_due(&settings, now, last).is_none()
        || settings
            .paused_until
            .as_deref()
            .and_then(|v| v.parse::<DateTime<Utc>>().ok())
            .is_some_and(|v| v > now)
    {
        return Ok(());
    }
    let cutoff = now - TimeDelta::days(1);
    let rows = store.summary(r, last.unwrap_or(cutoff).max(cutoff)).await?;
    send(store, r, &rows.iter().collect::<Vec<_>>(), now, true).await?;
    store.summarized(r, now).await
}
async fn send(
    store: &impl MailStore,
    r: Recipient,
    rows: &[&Notice],
    now: DateTime<Utc>,
    digest: bool,
) -> sqlx::Result<()> {
    if rows.is_empty() || store.mark(r, rows, Update::Claim(now)).await? == 0 {
        return Ok(());
    }
    match enqueue(store, r, rows, digest).await {
        Ok(true) => Ok(()),
        Ok(false) => store.mark(r, rows, Update::Drop).await.map(|_| ()),
        Err(e) => {
            store.mark(r, rows, Update::Release).await?;
            Err(e)
        }
    }
}
async fn enqueue(
    store: &impl MailStore,
    r: Recipient,
    rows: &[&Notice],
    digest: bool,
) -> sqlx::Result<bool> {
    let Some((to, business)) = store.address(r).await? else {
        return Ok(false);
    };
    if to.is_empty() {
        return Ok(false);
    }
    let language = store.language(r.user).await?;
    let (_, _, copy) = localized(&language);
    let api = env_or_default("PUBLIC_API_URL", DEFAULT_API_URL);
    let mut seen = HashSet::new();
    let mut links = Vec::new();
    for row in rows {
        if copy["events"][row.event.as_str()].is_string() && seen.insert(&row.event) {
            let token = store.token(r, &row.event).await?;
            links.push((
                row.event.clone(),
                format!(
                    "{}/hub/notification/v1/unsubscribe?token={token}",
                    api.trim_end_matches('/')
                ),
            ))
        }
    }
    let mail = render(rows, &language, &business, digest, &links, HUB_APP_URL);
    store
        .queue(&Message {
            to,
            subject: mail.subject,
            html: mail.body,
            text: mail.text,
            dedupe_key: format!("notif-email:{}-{}", rows[0].id, rows[rows.len() - 1].id),
            ..Default::default()
        })
        .await?;
    Ok(true)
}
