//! Shared platform primitives for the Onion Rust backend.

pub mod access_policy;
pub mod auth;
pub mod authorization;
pub mod backplane;
pub mod booking_outbox;
pub mod config;
pub mod cursor;
pub mod customers;
pub mod database;
pub mod dates;
pub mod device;
pub mod email;
pub mod erp_outbox;
pub mod errors;
pub mod eventbus;
pub mod feature_access;
pub mod feature_flags;
pub mod github;
pub mod http;
pub mod idempotency;
pub mod invoices;
pub mod json;
#[cfg(unix)]
pub mod media;
pub mod metrics;
pub mod money;
pub mod origins;
pub mod pos_history;
pub mod posoperator;
pub mod rate_limit;
pub mod search;
pub mod status;
pub mod storage;
pub mod subscription;
pub mod tenant;
pub mod trusted_proxy;
pub mod webpush;

#[cfg(test)]
pub(crate) static TEST_ENV_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());
