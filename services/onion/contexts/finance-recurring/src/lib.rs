pub mod api;
pub mod application;
pub mod domain;
pub mod infrastructure;
#[cfg(test)]
mod tests;
use voxie_contracts::contracts::finance::recurring_invoice::v1::types as wire;
