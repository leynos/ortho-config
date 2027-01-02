//! Fixture facade crate for the `package-workspace` regression tests.
//!
//! Stands in for the publishable `ortho_config` member. It consumes the
//! packaged macro and l10n siblings and re-exports `new_export`, the import
//! the packaged CLI relies on.

pub use ortho_config_macros::new_export;

pub fn facade() -> &'static str {
    ortho_l10n::base()
}
