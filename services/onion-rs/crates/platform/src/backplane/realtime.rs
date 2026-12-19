use super::Backplane;
mod socket;
use crate::{auth::AuthUser, http::json_response};
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
    Extension, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
pub use socket::{sockets, Membership};
use std::{sync::Arc, time::Duration};
use tokio::time::timeout;

fn zero(n: &i64) -> bool {
    *n == 0
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Event {
    pub topic: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "zero")]
    pub entity_id: i64,
    #[serde(default, skip_serializing_if = "zero")]
    pub actor_id: i64,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Ticket {
    user_id: i64,
    business_id: i64,
    #[serde(default)]
    is_console_admin: bool,
    #[serde(default)]
    platform: String,
    #[serde(default)]
    platform_user_id: i64,
    #[serde(default)]
    plan_id: i64,
    expires_at_unix_nano: i64,
}
fn now() -> i64 {
    chrono::Utc::now().timestamp_nanos_opt().unwrap_or(i64::MAX)
}
fn key(raw: &str) -> String {
    format!("auth:websocket-ticket:{:x}", Sha256::digest(raw.as_bytes()))
}
impl Backplane {
    pub(super) async fn issue(&self, u: &AuthUser) -> Option<String> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).ok()?;
        let raw = URL_SAFE_NO_PAD.encode(bytes);
        let record = Ticket {
            user_id: u.user_id,
            business_id: u.business_id,
            is_console_admin: u.is_console_admin,
            platform: u.platform.clone(),
            platform_user_id: u.platform_user_id,
            plan_id: u.plan_id,
            expires_at_unix_nano: now().checked_add(30_000_000_000)?,
        };
        if let Some(node) = self.nodes.first() {
            let value = serde_json::to_vec(&record).ok()?;
            timeout(Duration::from_secs(3), async {
                let mut conn = node.connection().await?;
                redis::cmd("SET")
                    .arg(key(&raw))
                    .arg(value)
                    .arg("EX")
                    .arg(30)
                    .query_async::<()>(&mut conn)
                    .await
            })
            .await
            .ok()?
            .ok()?;
        } else {
            let mut tickets = self.tickets.lock().await;
            while tickets
                .front()
                .is_some_and(|(_, t)| t.expires_at_unix_nano <= now())
            {
                tickets.pop_front();
            }
            if tickets.len() >= 100_000 {
                return None;
            }
            tickets.insert(key(&raw), record);
        }
        Some(raw)
    }
    pub(super) async fn consume(&self, raw: &str) -> Option<i64> {
        let key = key(raw.trim());
        let record: Ticket = if let Some(node) = self.nodes.first() {
            let value = timeout(Duration::from_secs(3), async {
                let mut conn = node.connection().await?;
                redis::cmd("GETDEL")
                    .arg(key)
                    .query_async::<Option<Vec<u8>>>(&mut conn)
                    .await
            })
            .await
            .ok()?
            .ok()??;
            serde_json::from_slice(&value).ok()?
        } else {
            self.tickets.lock().await.remove(&key)?
        };
        (record.expires_at_unix_nano > now() && record.user_id > 0).then_some(record.user_id)
    }
}
pub fn tickets(bus: Arc<Backplane>) -> Router {
    Router::new()
        .route("/pos/ws-ticket", post(issue))
        .route("/dash/ws-ticket", post(issue))
        .route("/flow/ws-ticket", post(issue))
        .with_state(bus)
}
async fn issue(
    State(bus): State<Arc<Backplane>>,
    Extension(user): Extension<AuthUser>,
) -> Response {
    if user.user_id == 0 {
        return (StatusCode::UNAUTHORIZED, "unauthorized\n").into_response();
    }
    let Some(ticket) = bus.issue(&user).await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "internal error\n").into_response();
    };
    let mut response = json_response(StatusCode::OK, &serde_json::json!({"ticket":ticket}));
    response.headers_mut().insert(
        "cache-control",
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
        .headers_mut()
        .insert("pragma", axum::http::HeaderValue::from_static("no-cache"));
    response.headers_mut().insert(
        "referrer-policy",
        axum::http::HeaderValue::from_static("no-referrer"),
    );
    response
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn ticket_is_consumed_once_and_never_after_expiry() {
        let bus = Backplane::new(vec![]);
        let user = AuthUser {
            user_id: 7,
            ..Default::default()
        };
        let raw = bus.issue(&user).await.unwrap();
        let (one, two) = tokio::join!(bus.consume(&raw), bus.consume(&raw));
        assert_eq!([one, two].into_iter().flatten().collect::<Vec<_>>(), [7]);
        let raw = bus.issue(&user).await.unwrap();
        bus.tickets
            .lock()
            .await
            .get_mut(&key(&raw))
            .unwrap()
            .expires_at_unix_nano = now();
        assert_eq!(bus.consume(&raw).await, None);
    }
}
