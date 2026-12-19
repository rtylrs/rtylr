//! Shared platform primitives for the Onion Rust backend.

pub mod auth;
pub mod authorization;
pub mod backplane;
pub mod booking_outbox;
pub mod config;
pub mod cursor;
pub mod database;
pub mod dates;
pub mod email;
pub mod erp_outbox;
pub mod errors;
pub mod eventbus;
pub mod feature_access;
pub mod feature_flags;
pub mod github;
pub mod http;
pub mod json;
#[cfg(unix)]
pub mod media;
pub mod money;
pub mod origins;
pub mod rate_limit;
pub mod search;
pub mod storage;
pub mod tenant;
pub mod webpush;
