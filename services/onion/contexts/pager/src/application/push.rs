use super::{Pager, PagerError, Ticket};
use onion_platform::webpush::Delivery;
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::sync::Mutex;

pub(super) type Rounds = Arc<Mutex<HashMap<i64, Arc<()>>>>;

#[derive(serde::Serialize)]
struct Payload<'a> {
    kind: &'a str,
    label: &'a str,
    venue: &'a str,
    token: &'a str,
}

fn topic(mut id: i64) -> String {
    let mut digits = Vec::new();
    while id > 0 {
        digits.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[(id % 36) as usize] as char);
        id /= 36;
    }
    format!("pager-{}", digits.into_iter().rev().collect::<String>())
}

impl Pager {
    pub(super) fn notify(&self, t: &Ticket, kind: &'static str, repeat: bool) {
        if self.sender.is_none() {
            return;
        }
        let pager = self.clone();
        let ticket = t.clone();
        tokio::spawn(async move {
            pager.push_once(&ticket, kind).await;
            if !repeat {
                return;
            }
            let round = Arc::new(());
            let current = |map: &HashMap<i64, Arc<()>>| {
                map.get(&ticket.id)
                    .is_some_and(|value| Arc::ptr_eq(value, &round))
            };
            pager.rounds.lock().await.insert(ticket.id, round.clone());
            for _ in 0..5 {
                tokio::time::sleep(Duration::from_secs(30)).await;
                if !current(&*pager.rounds.lock().await) {
                    return;
                }
                let Ok(fresh) = pager
                    .staff_ticket(ticket.business, ticket.id, chrono::Utc::now().naive_utc())
                    .await
                else {
                    break;
                };
                if fresh.status != "ready" || fresh.acknowledged.is_some() {
                    break;
                }
                pager.push_once(&fresh, kind).await;
            }
            let mut rounds = pager.rounds.lock().await;
            if current(&rounds) {
                rounds.remove(&ticket.id);
            }
        });
    }

    async fn push_once(&self, t: &Ticket, kind: &str) {
        if !matches!(
            tokio::time::timeout(Duration::from_secs(30), self.send_pushes(t, kind)).await,
            Ok(Ok(()))
        ) {
            eprintln!("Pager push delivery failed")
        }
    }

    async fn send_pushes(&self, t: &Ticket, kind: &str) -> Result<(), PagerError> {
        let Some(sender) = &self.sender else {
            return Ok(());
        };
        let subs = self.venues.browsers(t).await?;
        if subs.is_empty() {
            return Ok(());
        }
        let (name, _) = self.venues.profile(t.business).await?;
        let mut payload = onion_platform::json::encode_go_json(&Payload {
            kind,
            label: &t.label,
            venue: &name,
            token: &t.token,
        })
        .map_err(|_| PagerError::Internal)?;
        if payload.last() == Some(&b'\n') {
            payload.pop();
        }
        let topic = topic(t.id);
        let mut result = Ok(());
        for (id, sub) in subs {
            match sender
                .send(&sub, &payload, &topic, Duration::from_secs(600), "high")
                .await
            {
                Ok(Delivery::Accepted) => {}
                Ok(Delivery::Gone) => {
                    if self.venues.delete_browser(t.business, id).await.is_err() {
                        result = Err(PagerError::Internal)
                    }
                }
                Err(_) => result = Err(PagerError::Internal),
            }
        }
        result
    }
}
