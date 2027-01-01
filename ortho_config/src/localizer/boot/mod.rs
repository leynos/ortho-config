//! Boot and finalization lifecycle for command-line localizers.
//!
//! A command-line application translates help text before it can read a
//! `--locale` flag and learns its merged locale only after configuration has
//! loaded. [`BootLocalizer`] resolves the boot preference and attempts one
//! catalogue build through an application-supplied factory; the resulting
//! [`BootHandle`] exposes that [`LocalizerSnapshot`] for parsing and requires
//! an explicit completion:
//!
//! - [`BootHandle::finalize`] or [`BootHandle::finalize_with`] applies the
//!   merged preference and returns the final snapshot.
//! - [`BootHandle::complete_terminal`] ends a help, version, parse-failure,
//!   configuration-failure, or other terminal startup outcome without a
//!   localization-induced configuration read or a false missed-completion
//!   warning.
//! - Dropping a handle without either completion emits one structured
//!   `locale.boot_abandoned` warning unless the thread is unwinding.
//!
//! The runtime crate, `ortho_l10n`, keeps reusable lookup and formatting and
//! stays free of this command-line lifecycle policy.
//!
//! # Examples
//!
//! ```rust
//! use ortho_config::{
//!     BootLocalizer, FixedLocaleResolver, LanguageIdentifier, LocaleResolver, Localizer,
//!     LocalizerSelection, NoOpLocalizer, langid,
//! };
//! use std::convert::Infallible;
//! use std::sync::Arc;
//!
//! fn select(locale: &LanguageIdentifier) -> Result<LocalizerSelection, Infallible> {
//!     let localizer: Arc<dyn Localizer> = Arc::new(NoOpLocalizer::new());
//!     Ok(LocalizerSelection::new(localizer, locale.clone()))
//! }
//!
//! let resolver: Arc<dyn LocaleResolver> =
//!     Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
//! let handle = BootLocalizer::new(resolver, select).build();
//! assert_eq!(handle.snapshot().requested_locale(), &langid!("en-GB"));
//! assert!(!handle.build_failed());
//!
//! let final_snapshot = handle.finalize(Some("fr-CA"));
//! assert_eq!(final_snapshot.effective_locale(), Some(&langid!("fr-CA")));
//! ```

mod handle;
mod model;

pub use handle::{BootHandle, BootLocalizer, TerminalReason};
pub use model::{
    LocalizerBuildFailure, LocalizerBuildPhase, LocalizerSelection, LocalizerSnapshot,
};

#[cfg(test)]
#[path = "boot_localizer_tests.rs"]
mod boot_localizer;
