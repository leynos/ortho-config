//! Snapshot, selection, and failure-report types for the boot lifecycle.
//!
//! These data types carry one catalogue-construction outcome across the public
//! lifecycle boundary. They keep the application-supplied translator cloneable
//! through an `Arc`, record the requested preference separately from the
//! effective catalogue locale, and share any construction failure without
//! requiring the error type to be cloneable.

use crate::{LanguageIdentifier, Localizer, NoOpLocalizer};
use std::fmt;
use std::sync::Arc;

/// The outcome of one successful catalogue construction attempt.
///
/// A selection pairs the translator with the effective locale of the primary
/// catalogue that produced it. The factory supplies that effective locale; the
/// lifecycle never infers it from the requested preference, so a factory can
/// select a regional fallback such as `fr` for a `fr-CA` request or wrap an
/// already composed localizer.
///
/// # Examples
///
/// ```rust
/// use ortho_config::{Localizer, LocalizerSelection, NoOpLocalizer, langid};
/// use std::sync::Arc;
///
/// let localizer: Arc<dyn Localizer> = Arc::new(NoOpLocalizer::new());
/// let selection = LocalizerSelection::new(localizer, langid!("fr"));
/// assert_eq!(selection.effective_locale(), &langid!("fr"));
/// ```
#[derive(Clone)]
pub struct LocalizerSelection {
    /// Translator built for the effective catalogue.
    localizer: Arc<dyn Localizer>,
    /// Locale of the primary catalogue that supplied the translator.
    effective_locale: LanguageIdentifier,
}

impl LocalizerSelection {
    /// Pair a translator with the effective primary catalogue locale.
    ///
    /// Pass the locale of the catalogue that actually supplied the translator,
    /// not the requested preference. An already composed localizer is accepted
    /// unchanged through its `Arc`.
    #[must_use]
    pub fn new(localizer: Arc<dyn Localizer>, effective_locale: LanguageIdentifier) -> Self {
        Self {
            localizer,
            effective_locale,
        }
    }

    /// Clone the selected translator.
    #[must_use]
    pub fn localizer(&self) -> Arc<dyn Localizer> {
        Arc::clone(&self.localizer)
    }

    /// Borrow the effective primary catalogue locale.
    #[must_use]
    pub const fn effective_locale(&self) -> &LanguageIdentifier {
        &self.effective_locale
    }
}

impl fmt::Debug for LocalizerSelection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalizerSelection")
            .field("effective_locale", &self.effective_locale)
            .field("localizer", &"<localizer>")
            .finish()
    }
}

/// The lifecycle transition that attempted to build a localizer.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalizerBuildPhase {
    /// The boot snapshot built before command-line parsing.
    Boot,
    /// The final snapshot built after configuration merged.
    Final,
}

/// A shared report of one failed catalogue construction attempt.
///
/// The report records the transition that failed, the preference that was
/// requested, and the factory's original typed error. Callers retain it by
/// cloning the containing `Arc`; the error itself need not implement `Clone`.
#[derive(Debug)]
pub struct LocalizerBuildFailure<E> {
    /// Transition whose build attempt failed.
    phase: LocalizerBuildPhase,
    /// Requested locale preference passed to the factory for that attempt.
    requested_locale: LanguageIdentifier,
    /// Original error returned by the factory.
    error: E,
}

impl<E> LocalizerBuildFailure<E> {
    /// Return the transition whose build attempt failed.
    #[must_use]
    pub const fn phase(&self) -> LocalizerBuildPhase {
        self.phase
    }

    /// Return the requested locale preference passed to the factory.
    #[must_use]
    pub const fn requested_locale(&self) -> &LanguageIdentifier {
        &self.requested_locale
    }

    /// Borrow the factory's original error.
    #[must_use]
    pub const fn error(&self) -> &E {
        &self.error
    }
}

/// One immutable view of a selected translator for a lifecycle phase.
///
/// A snapshot exposes the preference that was requested, the effective
/// catalogue locale when construction succeeded, a cloneable translator, and
/// any shared failure report. A failed construction substitutes a
/// [`NoOpLocalizer`] and has no effective locale. Cloning the snapshot clones
/// only cheap shared handles, so a retained boot snapshot stays usable and
/// unchanged after the handle is finalized.
#[must_use = "a locale snapshot carries the translator for parsing or later messages"]
pub struct LocalizerSnapshot<E> {
    /// Locale preference resolved for this phase.
    requested_locale: LanguageIdentifier,
    /// Effective primary catalogue locale when construction succeeded.
    effective_locale: Option<LanguageIdentifier>,
    /// Translator for this snapshot; a no-op localizer when construction failed.
    localizer: Arc<dyn Localizer>,
    /// Shared report of the construction failure, when one occurred.
    failure: Option<Arc<LocalizerBuildFailure<E>>>,
}

impl<E> LocalizerSnapshot<E> {
    /// Build a successful snapshot from a selected translator.
    pub(super) fn selected(
        requested_locale: LanguageIdentifier,
        selection: LocalizerSelection,
    ) -> Self {
        Self {
            requested_locale,
            effective_locale: Some(selection.effective_locale),
            localizer: selection.localizer,
            failure: None,
        }
    }

    /// Build a failed snapshot with a no-op translator and shared report.
    pub(super) fn failed(
        requested_locale: LanguageIdentifier,
        phase: LocalizerBuildPhase,
        error: E,
    ) -> Self {
        let failure = LocalizerBuildFailure {
            phase,
            requested_locale: requested_locale.clone(),
            error,
        };
        let localizer: Arc<dyn Localizer> = Arc::new(NoOpLocalizer::new());
        Self {
            requested_locale,
            effective_locale: None,
            localizer,
            failure: Some(Arc::new(failure)),
        }
    }

    /// Return the requested preference for this phase.
    #[must_use]
    pub const fn requested_locale(&self) -> &LanguageIdentifier {
        &self.requested_locale
    }

    /// Return the effective primary catalogue locale when construction succeeded.
    ///
    /// A failed construction returns `None`, because its fallback is a no-op
    /// localizer with no catalogue.
    #[must_use]
    pub const fn effective_locale(&self) -> Option<&LanguageIdentifier> {
        self.effective_locale.as_ref()
    }

    /// Clone the translator for this snapshot.
    ///
    /// A failed construction returns a [`NoOpLocalizer`], whose `message`
    /// method falls back to the caller's source copy and leaves Clap's stock
    /// diagnostics in place.
    #[must_use]
    pub fn localizer(&self) -> Arc<dyn Localizer> {
        Arc::clone(&self.localizer)
    }

    /// Report whether this snapshot's construction attempt failed.
    #[must_use]
    pub const fn build_failed(&self) -> bool {
        self.failure.is_some()
    }

    /// Clone the shared failure report, when construction failed.
    ///
    /// Cloning the report retains it independently of the snapshot without
    /// requiring the factory error to implement `Clone`.
    #[must_use]
    pub fn build_failure(&self) -> Option<Arc<LocalizerBuildFailure<E>>> {
        self.failure.as_ref().map(Arc::clone)
    }
}

impl<E> Clone for LocalizerSnapshot<E> {
    fn clone(&self) -> Self {
        Self {
            requested_locale: self.requested_locale.clone(),
            effective_locale: self.effective_locale.clone(),
            localizer: Arc::clone(&self.localizer),
            failure: self.failure.clone(),
        }
    }
}

impl<E> fmt::Debug for LocalizerSnapshot<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalizerSnapshot")
            .field("requested_locale", &self.requested_locale)
            .field("effective_locale", &self.effective_locale)
            .field("build_failed", &self.build_failed())
            .field(
                "failure_phase",
                &self.failure.as_ref().map(|failure| failure.phase()),
            )
            .field("localizer", &"<localizer>")
            .finish()
    }
}
