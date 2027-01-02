//! Fixture leaf crate for the `package-workspace` regression tests.
//!
//! Stands in for the publishable `ortho_l10n` member: the shared base the
//! facade depends on, so the published closure has a leaf below the edge the
//! tests break.

pub fn base() -> &'static str {
    "base"
}
