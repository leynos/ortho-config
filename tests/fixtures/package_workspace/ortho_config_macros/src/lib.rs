//! Fixture macro crate for the `package-workspace` regression tests.
//!
//! Stands in for the publishable `ortho_config_macros` member. Its
//! `new_export` is the same-version export the facade imports, and removing it
//! must make the packaged facade fail verification with E0432.

pub fn new_export() -> &'static str {
    "new"
}
