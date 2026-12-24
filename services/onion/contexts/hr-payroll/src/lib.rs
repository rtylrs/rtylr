//! HR payroll bounded context.

pub mod api;
pub mod application;
pub mod domain;
pub mod infrastructure;

pub use application::notify_payroll_period_open;
