pub mod api;
pub mod application;
pub mod domain;
pub mod infrastructure;
use voxie_contracts::contracts::finance::bank_account::v1::types as bank;
use voxie_contracts::contracts::finance::journal::v1::types as journal;
#[cfg(test)]
mod tests;
use voxie_contracts::contracts::finance::account::v1::types as wire;
