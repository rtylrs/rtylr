//! POS peripherals, carried over from the Tauri POS core without the Tauri
//! command layer. Every operation in `commands` blocks on I/O: run it on a
//! background task.

pub mod commands;
pub mod hardware;
pub mod transport;
pub mod util;
pub mod validation;

pub use commands::{discovery, drawer, health, kds, printer, receipt};
