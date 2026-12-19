use crate::domain::{
    delivery::{payload, Notice},
    schedule::hold_until,
    Recipient,
};
use chrono::{DateTime, TimeDelta, Utc};
use onion_platform::{
    config::HUB_APP_URL,
    json::encode_go_json,
    webpush::{Delivery, Sender, Subscription},
};
use std::time::Duration;
use voxie_contracts::contracts::hub::notification::v1::types::DeliverySettings;

pub enum Update {
    Defer(DateTime<Utc>),
    Drop,
    Claim(DateTime<Utc>),
    Release,
}
#[async_trait::async_trait]
pub trait PushStore: Sync {
    async fn due(&self, now: DateTime<Utc>) -> sqlx::Result<Vec<Notice>>;
    async fn delivery(&self, r: Recipient) -> sqlx::Result<DeliverySettings>;
    async fn devices(&self, user: i64) -> sqlx::Result<Vec<(i64, Subscription)>>;
    async fn forget(&self, user: i64, id: i64) -> sqlx::Result<()>;
    async fn update(&self, r: Recipient, rows: &[&Notice], change: Update) -> sqlx::Result<u64>;
    async fn language(&self, user: i64) -> sqlx::Result<String>;
}
fn base36(mut id: i64) -> String {
    let mut result = Vec::new();
    while id > 0 {
        result.push(char::from_digit((id % 36) as u32, 36).unwrap());
        id /= 36
    }
    result.into_iter().rev().collect()
}
pub async fn send_due(store: &impl PushStore, now: DateTime<Utc>) -> Result<(), String> {
    let Some(sender) = Sender::from_env() else {
        return Ok(());
    };
    let rows = store.due(now).await.map_err(|e| e.to_string())?;
    for group in rows.chunk_by(|a, b| a.business == b.business && a.user == b.user) {
        if group_delivery(store, &sender, group, now).await.is_err() {
            eprintln!(
                "notifications: push failed for business {} user {}",
                group[0].business, group[0].user
            );
        }
    }
    Ok(())
}
async fn group_delivery(
    store: &impl PushStore,
    sender: &Sender,
    group: &[Notice],
    now: DateTime<Utc>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let r = Recipient {
        business: group[0].business,
        user: group[0].user,
    };
    let until = hold_until(&store.delivery(r).await?, now);
    let (held, ready): (Vec<_>, Vec<_>) =
        group.iter().partition(|n| until > now && !n.breakthrough);
    store.update(r, &held, Update::Defer(until)).await?;
    let (done, live): (Vec<_>, Vec<_>) = ready.into_iter().partition(|n| n.handled);
    store.update(r, &done, Update::Drop).await?;
    if live.is_empty() {
        return Ok(());
    }
    let devices = store.devices(r.user).await?;
    if devices.is_empty() {
        store.update(r, &live, Update::Drop).await?;
        return Ok(());
    }
    let lang = store.language(r.user).await?;
    let mut bytes =
        encode_go_json(&payload(&live, &lang, HUB_APP_URL).ok_or("invalid notification")?)?;
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    if store.update(r, &live, Update::Claim(now)).await? == 0 {
        return Ok(());
    }
    let topic = format!("rtylr-{}-{}", base36(r.business), base36(r.user));
    let mut accepted = false;
    let mut failed = false;
    for (id, device) in devices {
        match sender
            .send(
                &device,
                &bytes,
                &topic,
                Duration::from_secs(43200),
                "normal",
            )
            .await
        {
            Ok(Delivery::Accepted) => accepted = true,
            Ok(Delivery::Gone) => failed |= store.forget(r.user, id).await.is_err(),
            Err(_) => failed = true,
        }
    }
    if !accepted && failed {
        let change = if now - live[0].created.and_utc() > TimeDelta::hours(1) {
            Update::Drop
        } else {
            Update::Release
        };
        store.update(r, &live, change).await?;
        return Err("push failed".into());
    }
    Ok(())
}
