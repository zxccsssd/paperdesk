//! SQLite schema descriptors and migration plan for the frozen M1 baseline.

mod migrations;
mod tables;

pub use migrations::*;
pub use tables::*;
