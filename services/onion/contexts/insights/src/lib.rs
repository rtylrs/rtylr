use voxie_contracts::contracts::insights::register::v1::types as register;
use voxie_contracts::contracts::insights::report::v1::types as reports;
pub mod api;
pub mod application;
pub mod domain;
pub mod infrastructure;
#[cfg(test)]
mod tests;
use voxie_contracts::contracts::insights::financial::v1::types as financial;
