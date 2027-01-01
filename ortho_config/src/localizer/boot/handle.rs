//! Boot-localizer builder, handle typestate, and terminal-completion guard.

use super::model::{LocalizerBuildPhase, LocalizerSelection, LocalizerSnapshot};
use crate::{LanguageIdentifier, LocaleResolver};
use std::sync::Arc;

/// Event recorded when a live boot handle is dropped without completion.
const BOOT_ABANDONED_EVENT: &str = "locale.boot_abandoned";

/// An application-defined startup outcome that ends before finalization.
///
/// Terminal outcomes complete a boot handle without forcing a configuration
/// load. The variants cover the common command-line exits; applications with
/// another startup exit can use [`TerminalReason::Other`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalReason {
    /// Help text was requested and printed.
    Help,
    /// Version text was requested and printed.
    Version,
    /// Command-line parsing failed and a diagnostic was printed.
    ParseFailure,
    /// Configuration loading or validation failed.
    ConfigurationFailure,
    /// Another startup outcome ended the invocation before finalization.
    Other,
}

/// Builds boot and final locale snapshots through one application-supplied factory.
///
/// The factory is a callable shaped like
/// `Fn(&LanguageIdentifier) -> Result<LocalizerSelection, E>`, where `E` is its
/// error type. It is invoked once per explicit transition and receives the
/// resolved preference; it decides which catalogue supplies the translator and
/// reports that catalogue's effective locale. Supply an already composed
/// localizer or pick a registered catalogue by matching the preference inside
/// the callback. Never infer the effective locale from the request, and do not
/// fetch resource strings only: a different catalogue may supply them. The
/// builder stores the resolver and factory by value and consumes them into the
/// handle.
///
/// The factory owns no retry loop, backoff timer, global localizer, logging
/// subscriber, or output banner. The application chooses any retry policy.
///
/// # Examples
///
/// ```rust
/// use ortho_config::{
///     BootLocalizer, FixedLocaleResolver, LanguageIdentifier, LocaleResolver, Localizer,
///     LocalizerSelection, NoOpLocalizer, TerminalReason, langid,
/// };
/// use std::convert::Infallible;
/// use std::sync::Arc;
///
/// fn select(locale: &LanguageIdentifier) -> Result<LocalizerSelection, Infallible> {
///     let localizer: Arc<dyn Localizer> = Arc::new(NoOpLocalizer::new());
///     Ok(LocalizerSelection::new(localizer, locale.clone()))
/// }
///
/// let resolver: Arc<dyn LocaleResolver> =
///     Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
/// let handle = BootLocalizer::new(resolver, select).build();
/// assert_eq!(handle.snapshot().requested_locale(), &langid!("en-GB"));
/// handle.complete_terminal(TerminalReason::Help);
/// ```
pub struct BootLocalizer<F> {
    /// Resolver that answers the boot moment and supplies the final fallback.
    resolver: Arc<dyn LocaleResolver>,
    /// Factory that attempts one catalogue build per transition.
    factory: F,
}

impl<F> BootLocalizer<F> {
    /// Create a builder from a shared resolver and a catalogue factory.
    ///
    /// The resolver is asked [`LocaleResolver::boot_locale`] once during
    /// [`Self::build`]. A resolver such as `EnvLocaleResolver` may answer
    /// differently on each call, so the boot preference is captured once and
    /// never re-asked. Holding the resolver as `Arc<dyn LocaleResolver>` lets
    /// one resolver instance back several builders and components. The factory
    /// is stored by value.
    #[must_use]
    pub const fn new(resolver: Arc<dyn LocaleResolver>, factory: F) -> Self {
        Self { resolver, factory }
    }
}

impl<F, E> BootLocalizer<F>
where
    F: Fn(&LanguageIdentifier) -> Result<LocalizerSelection, E>,
{
    /// Resolve the boot preference and attempt one catalogue build.
    ///
    /// The returned [`BootHandle`] owns the boot [`LocalizerSnapshot`] and
    /// exactly one completion obligation. Calling [`Self::build`] once is the
    /// only way to obtain a handle.
    pub fn build(self) -> BootHandle<F, E> {
        let requested = self.resolver.boot_locale();
        let snapshot = attempt_build(requested, LocalizerBuildPhase::Boot, &self.factory);
        BootHandle {
            resolver: self.resolver,
            factory: self.factory,
            snapshot,
            guard: CompletionGuard::armed(),
        }
    }
}

/// Resolve one preference and attempt one build, never retrying.
fn attempt_build<E>(
    requested_locale: LanguageIdentifier,
    phase: LocalizerBuildPhase,
    factory: &impl Fn(&LanguageIdentifier) -> Result<LocalizerSelection, E>,
) -> LocalizerSnapshot<E> {
    match factory(&requested_locale) {
        Ok(selection) => LocalizerSnapshot::selected(requested_locale, selection),
        Err(error) => LocalizerSnapshot::failed(requested_locale, phase, error),
    }
}

/// A live boot handle that must be completed explicitly.
///
/// The handle is deliberately not [`Clone`]: the unique handle owns the one
/// completion obligation. Its snapshot is read by reference through
/// [`Self::snapshot`], and that snapshot and its translator may be cloned and
/// retained; a cloned translator carries no obligation. The handle exposes
/// three dispositions:
///
/// - [`Self::finalize`] or [`Self::finalize_with`] consumes it and returns the
///   final snapshot.
/// - [`Self::complete_terminal`] consumes it for a terminal startup outcome.
/// - Dropping it without either emits one `locale.boot_abandoned` warning
///   unless the thread is unwinding.
///
/// A retained boot snapshot stays usable and unchanged after finalization.
/// Typestate controls handle completion; it cannot prevent a caller cloning
/// and retaining the exposed translator.
#[must_use = "a live boot handle reports a missed completion warning when dropped"]
pub struct BootHandle<F, E> {
    /// Resolver retained for finalization.
    resolver: Arc<dyn LocaleResolver>,
    /// Factory reused by finalization; no extra build attempt is made.
    factory: F,
    /// Boot snapshot used for parsing and early diagnostics.
    snapshot: LocalizerSnapshot<E>,
    /// Guard that warns once if this handle is dropped pending completion.
    guard: CompletionGuard,
}

impl<F, E> BootHandle<F, E> {
    /// Borrow the boot snapshot.
    ///
    /// The snapshot's translator is cloned with [`LocalizerSnapshot::localizer`]
    /// and passed to parsing helpers. The snapshot remains valid after
    /// finalization.
    #[must_use]
    pub const fn snapshot(&self) -> &LocalizerSnapshot<E> {
        &self.snapshot
    }

    /// Report whether the current snapshot's build attempt failed.
    ///
    /// The flag describes the current handle snapshot only. A successful final
    /// rebuild clears the flag for the final snapshot, while a caller that
    /// retained the boot failure report can still inspect it.
    #[must_use]
    pub const fn build_failed(&self) -> bool {
        self.snapshot.build_failed()
    }
}

impl<F, E> BootHandle<F, E>
where
    F: Fn(&LanguageIdentifier) -> Result<LocalizerSelection, E>,
{
    /// Apply the merged preference and return the final snapshot.
    ///
    /// `explicit` is the merged override supplied by the application, trimmed
    /// and parsed by the resolver's [`LocaleResolver::merged_locale`] rules.
    /// This method disarms the missed-completion guard, asks the stored
    /// resolver's `merged_locale` exactly once, and reuses the factory for one
    /// build attempt. An unchanged preference still triggers a fresh build, so
    /// the final snapshot reflects the merged state.
    ///
    /// The returned [`LocalizerSnapshot`] has no transition methods. The
    /// original boot snapshot retained by the caller remains valid and
    /// unchanged.
    #[must_use = "the final snapshot carries the translator for later messages"]
    pub fn finalize(mut self, explicit: Option<&str>) -> LocalizerSnapshot<E> {
        // Disarm before destructuring so no user-defined destructor in the
        // moved fields can observe an armed guard.
        self.guard.disarm();
        let Self {
            resolver, factory, ..
        } = self;
        let requested = resolver.merged_locale(explicit);
        attempt_build(requested, LocalizerBuildPhase::Final, &factory)
    }

    /// Apply the merged preference through a replacement resolver.
    ///
    /// Use this when configuration merged the locale into a resolver that
    /// carries a configured value, such as `ConfigLocaleResolver`. The
    /// replacement's `merged_locale` is asked once with `explicit` and the
    /// stored factory is reused for one build attempt. Resolver-internal
    /// fallback may itself consult boot policy; this method never asks the
    /// original resolver's merged moment. The guard is disarmed before any
    /// replacement resolver code runs.
    #[must_use = "the final snapshot carries the translator for later messages"]
    pub fn finalize_with(
        mut self,
        replacement: Arc<dyn LocaleResolver>,
        explicit: Option<&str>,
    ) -> LocalizerSnapshot<E> {
        // Disarm before destructuring so the stored resolver and its
        // destructor cannot run while the guard is still armed.
        self.guard.disarm();
        let Self { factory, .. } = self;
        let requested = replacement.merged_locale(explicit);
        drop(replacement);
        attempt_build(requested, LocalizerBuildPhase::Final, &factory)
    }

    /// Consume the handle for a terminal startup outcome.
    ///
    /// Call this for help, version, parse failures, configuration failures,
    /// and other startup exits that end before finalization. It disarms the
    /// missed-completion guard, performs no further locale resolution, no
    /// configuration read, and no catalogue build, and returns `()`.
    pub fn complete_terminal(mut self, _reason: TerminalReason) {
        self.guard.disarm();
    }
}

/// A private, non-generic guard that reports one abandoned live boot handle.
///
/// Implementing `Drop` on a non-generic guard rather than on the generic
/// [`BootHandle`] avoids the specialization problem and lets the handle's
/// fields, including the application factory, move out on either completion
/// route. Only a live handle arms the guard.
struct CompletionGuard {
    /// Whether the handle is still awaiting an explicit completion.
    armed: bool,
}

impl CompletionGuard {
    /// Create an armed guard for a live boot handle.
    const fn armed() -> Self {
        Self { armed: true }
    }

    /// Disarm before user code or a completion transition runs.
    const fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for CompletionGuard {
    fn drop(&mut self) {
        if self.armed && !std::thread::panicking() {
            tracing::warn!(
                event = BOOT_ABANDONED_EVENT,
                "boot localizer handle dropped without completion"
            );
        }
    }
}
