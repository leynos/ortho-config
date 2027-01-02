//! Fixture test-helpers crate for the `package-workspace` regression tests.
//!
//! Stands in for the publishable `ortho_config_test_helpers` member. Its
//! manifest restricts publishing to crates.io, so the target must name the
//! registry explicitly for the staged verification to resolve.

pub fn helper() -> &'static str {
    "helper"
}
