//! Typed RTYLR API client.
//!
//! `contracts` is generated from `voxie/gen/openapi` at build time and mirrors
//! the contract namespaces, e.g. `contracts::erp::product::v1::ProductServiceClient`.

mod client;
mod error;
pub mod wire;

pub use client::{Body, Client, Method, SessionEvent, Tokens, BUSINESS_ID_HEADER};
pub use error::ApiError;
pub use wire::Int64;

#[allow(
    clippy::all,
    non_camel_case_types,
    non_snake_case,
    dead_code,
    rustdoc::all,
    unused_variables
)]
pub mod contracts {
    include!(concat!(env!("OUT_DIR"), "/contracts.rs"));
}
