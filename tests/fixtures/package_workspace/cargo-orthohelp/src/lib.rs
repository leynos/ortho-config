//! Fixture CLI crate for the `package-workspace` regression tests.
//!
//! Stands in for the publishable `cargo-orthohelp` member. It imports the
//! facade's `new_export`, so removing that re-export must fail this crate's
//! verification with E0432.

use ortho_config::new_export;

pub fn cli() -> &'static str {
    new_export()
}
