pub mod api;
pub mod application;
pub mod domain;
pub mod infrastructure;
#[cfg(test)]
mod tests;
use voxie_contracts::contracts::finance::{report::v1::types as report, tax::v1::types as tax};
