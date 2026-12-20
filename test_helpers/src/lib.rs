//! Test helpers shared across crates.
//!
//! Shared process supervision, coverage and text utilities for tests.
//!
//! Usage scope:
//! - Intended for test code only; do not use in production binaries or libraries.

pub mod coverage;
pub mod process;
pub mod text;
