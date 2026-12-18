//! Blocking HTTP transport. Call it from a background task, never the UI thread.
//!
//! Mirrors `@voxire/api`'s session rules: bearer token, pinned `X-Business-Id`,
//! one refresh-and-retry on a real session rejection, and no sign-out for the
//! 401s the backend raises while the token is still valid.

use crate::error::ApiError;
use crate::wire::token_business_id;
use parking_lot::{Mutex, RwLock};
use std::sync::Arc;
use std::time::Duration;

pub const BUSINESS_ID_HEADER: &str = "X-Business-Id";
const MAX_BODY_BYTES: u64 = 8 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const REFRESH_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

pub enum Body {
    None,
    Json(serde_json::Value),
    Bytes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
}

/// Session changes the UI and the secret store react to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// New or refreshed tokens; persist them.
    TokensChanged(Tokens),
    /// The server rejected the session and refresh failed; show sign-in.
    Ended,
    /// MFA enrollment or verification is outstanding.
    MfaRequired,
    /// Requests would now act on a different business than the one loaded.
    BusinessMismatch {
        expected: Option<i64>,
        actual: Option<i64>,
    },
}

type Listener = Arc<dyn Fn(SessionEvent) + Send + Sync>;

struct Inner {
    agent: ureq::Agent,
    base_url: RwLock<String>,
    tokens: RwLock<Option<Tokens>>,
    pinned_business: RwLock<Option<i64>>,
    refresh_lock: Mutex<()>,
    listener: RwLock<Option<Listener>>,
}

/// Cheap to clone; all clones share one session.
#[derive(Clone)]
pub struct Client(Arc<Inner>);

/// 401 bodies that do not mean the bearer token is dead.
const NON_SESSION_401: &[&str] = &[
    "authorization unavailable",
    "email verification required",
    "account activation required",
    "mfa enrollment required",
    "mfa verification required",
    "mfa verification unavailable",
    "invalid email or password",
    "google code is invalid or expired",
    "current password is incorrect",
    "internal authority token required",
];

enum Refresh {
    Refreshed,
    Rejected,
    Unavailable,
}

impl Client {
    pub fn new(base_url: impl Into<String>) -> Self {
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(REQUEST_TIMEOUT))
            .user_agent(concat!("rtylr-desktop/", env!("CARGO_PKG_VERSION")))
            .build();
        Self(Arc::new(Inner {
            agent: config.into(),
            base_url: RwLock::new(base_url.into().trim_end_matches('/').to_string()),
            tokens: RwLock::new(None),
            pinned_business: RwLock::new(None),
            refresh_lock: Mutex::new(()),
            listener: RwLock::new(None),
        }))
    }

    pub fn base_url(&self) -> String {
        self.0.base_url.read().clone()
    }

    pub fn set_base_url(&self, url: impl Into<String>) {
        *self.0.base_url.write() = url.into().trim_end_matches('/').to_string();
    }

    pub fn on_session_event(&self, f: impl Fn(SessionEvent) + Send + Sync + 'static) {
        *self.0.listener.write() = Some(Arc::new(f));
    }

    /// Installs a session and pins its business, e.g. after sign-in or an
    /// explicit business switch.
    pub fn set_tokens(&self, tokens: Option<Tokens>) {
        *self.0.pinned_business.write() =
            tokens.as_ref().and_then(|t| token_business_id(&t.access));
        *self.0.tokens.write() = tokens;
    }

    pub fn tokens(&self) -> Option<Tokens> {
        self.0.tokens.read().clone()
    }

    pub fn is_signed_in(&self) -> bool {
        self.0.tokens.read().is_some()
    }

    pub fn pinned_business_id(&self) -> Option<i64> {
        *self.0.pinned_business.read()
    }

    fn emit(&self, event: SessionEvent) {
        let listener = self.0.listener.read().clone();
        if let Some(l) = listener {
            l(event);
        }
    }

    pub fn send_json<T: serde::de::DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        query: &[(&'static str, String)],
        body: Body,
    ) -> Result<T, ApiError> {
        let bytes = self.send(method, path, query, body)?;
        let slice: &[u8] = if bytes.iter().all(u8::is_ascii_whitespace) {
            b"{}"
        } else {
            &bytes
        };
        serde_json::from_slice(slice).map_err(|e| ApiError::Decode(format!("{path}: {e}")))
    }

    pub fn send_bytes(
        &self,
        method: Method,
        path: &str,
        query: &[(&'static str, String)],
        body: Body,
    ) -> Result<Vec<u8>, ApiError> {
        self.send(method, path, query, body)
    }

    fn send(
        &self,
        method: Method,
        path: &str,
        query: &[(&'static str, String)],
        body: Body,
    ) -> Result<Vec<u8>, ApiError> {
        let sent = self.tokens().map(|t| t.access);
        let (status, bytes) = self.raw(method, path, query, &body, sent.as_deref())?;
        if (200..300).contains(&status) {
            return Ok(bytes);
        }
        let message = error_message(&bytes);

        if status == 401 {
            let lower = message.as_deref().map(str::to_lowercase);
            if matches!(
                lower.as_deref(),
                Some("mfa enrollment required" | "mfa verification required")
            ) {
                self.emit(SessionEvent::MfaRequired);
                return Err(ApiError::MfaRequired);
            }
            let rejects_session = lower
                .as_deref()
                .is_none_or(|m| !NON_SESSION_401.contains(&m));
            let Some(sent) = sent.filter(|_| rejects_session) else {
                return Err(ApiError::Http { status, message });
            };
            return match self.refresh_after(&sent) {
                Refresh::Refreshed => {
                    let fresh = self.tokens().map(|t| t.access);
                    let before = token_business_id(&sent);
                    let after = fresh.as_deref().and_then(token_business_id);
                    if before != after {
                        self.emit(SessionEvent::BusinessMismatch {
                            expected: before,
                            actual: after,
                        });
                        return Err(ApiError::BusinessMismatch);
                    }
                    let (status, bytes) = self.raw(method, path, query, &body, fresh.as_deref())?;
                    if (200..300).contains(&status) {
                        Ok(bytes)
                    } else {
                        Err(ApiError::from_status(status, error_message(&bytes)))
                    }
                }
                Refresh::Rejected => {
                    self.end_session();
                    Err(ApiError::SessionEnded)
                }
                Refresh::Unavailable => Err(ApiError::Http { status, message }),
            };
        }

        if status == 409 && is_business_mismatch(&bytes) {
            self.emit(SessionEvent::BusinessMismatch {
                expected: self.pinned_business_id(),
                actual: None,
            });
            return Err(ApiError::BusinessMismatch);
        }
        Err(ApiError::from_status(status, message))
    }

    fn end_session(&self) {
        *self.0.tokens.write() = None;
        self.emit(SessionEvent::Ended);
    }

    /// Single-flight refresh: a caller that waited on another refresh retries
    /// with that result instead of refreshing again.
    fn refresh_after(&self, sent: &str) -> Refresh {
        let _guard = self.0.refresh_lock.lock();
        let current = self.tokens();
        let Some(current) = current else {
            return Refresh::Rejected;
        };
        if current.access != sent {
            return Refresh::Refreshed;
        }
        let Some(refresh) = current.refresh.clone() else {
            return Refresh::Rejected;
        };
        let url = format!("{}/common/auth/v1/refresh", self.base_url());
        let result = self
            .0
            .agent
            .post(&url)
            .config()
            .timeout_global(Some(REFRESH_TIMEOUT))
            .build()
            .send_json(serde_json::json!({ "refresh_token": refresh }));
        let mut resp = match result {
            Ok(r) => r,
            Err(_) => return Refresh::Unavailable,
        };
        let status = resp.status().as_u16();
        if status == 401 {
            return Refresh::Rejected;
        }
        if !(200..300).contains(&status) {
            return Refresh::Unavailable;
        }
        let token = resp
            .body_mut()
            .read_json::<serde_json::Value>()
            .ok()
            .and_then(|v| v.get("token").and_then(|t| t.as_str()).map(str::to_string))
            .filter(|t| !t.is_empty());
        let Some(token) = token else {
            return Refresh::Unavailable;
        };
        let tokens = Tokens {
            access: token,
            refresh: Some(refresh),
        };
        *self.0.tokens.write() = Some(tokens.clone());
        self.emit(SessionEvent::TokensChanged(tokens));
        Refresh::Refreshed
    }

    fn raw(
        &self,
        method: Method,
        path: &str,
        query: &[(&'static str, String)],
        body: &Body,
        token: Option<&str>,
    ) -> Result<(u16, Vec<u8>), ApiError> {
        let url = format!("{}{}", self.base_url(), path);
        let pinned = self.pinned_business_id();
        macro_rules! prepare {
            ($req:expr) => {{
                let mut req = $req;
                for (k, v) in query {
                    req = req.query(*k, v);
                }
                req = req.header("Accept", "application/json");
                if let Some(t) = token {
                    req = req.header("Authorization", &format!("Bearer {t}"));
                    if let Some(b) = pinned {
                        req = req.header(BUSINESS_ID_HEADER, &b.to_string());
                    }
                }
                req
            }};
        }
        let agent = &self.0.agent;
        let result = match method {
            Method::Get => prepare!(agent.get(&url)).call(),
            Method::Delete => match body {
                Body::None => prepare!(agent.delete(&url)).call(),
                Body::Json(v) => prepare!(agent.delete(&url)).force_send_body().send_json(v),
                Body::Bytes(b) => prepare!(agent.delete(&url)).force_send_body().send(&b[..]),
            },
            Method::Post | Method::Put | Method::Patch => {
                let req = match method {
                    Method::Post => agent.post(&url),
                    Method::Put => agent.put(&url),
                    _ => agent.patch(&url),
                };
                let req = prepare!(req);
                match body {
                    Body::None => req.send_empty(),
                    Body::Json(v) => req.send_json(v),
                    Body::Bytes(b) => req.send(&b[..]),
                }
            }
        };
        let mut resp = result.map_err(|e| ApiError::Network(e.to_string()))?;
        let status = resp.status().as_u16();
        let bytes = resp
            .body_mut()
            .with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_vec()
            .map_err(|e| ApiError::Network(e.to_string()))?;
        Ok((status, bytes))
    }
}

fn error_message(bytes: &[u8]) -> Option<String> {
    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) {
        for key in ["message", "error", "detail"] {
            if let Some(s) = v.get(key).and_then(|m| m.as_str()) {
                let s = s.trim();
                if !s.is_empty() {
                    return Some(s.to_string());
                }
            }
        }
        return None;
    }
    let text = String::from_utf8_lossy(bytes).trim().to_string();
    (!text.is_empty() && text.len() < 500).then_some(text)
}

fn is_business_mismatch(bytes: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(bytes).is_ok_and(|v| {
        ["code", "error", "message"]
            .iter()
            .any(|k| v.get(k).and_then(|m| m.as_str()) == Some("business_mismatch"))
    })
}
