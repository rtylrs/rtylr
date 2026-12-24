pub mod api;
pub mod application;
pub mod domain;
pub mod events;
pub mod infrastructure;
#[cfg(test)]
mod tests;
use voxie_contracts::contracts::erp::inventory::v1::types as wire;
