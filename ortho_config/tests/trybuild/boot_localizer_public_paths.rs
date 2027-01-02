//! Trybuild fixture locking the public boot-localizer paths.
//!
//! This file must compile. It imports every public lifecycle type through
//! both documented paths and cross-assigns values between them, so a type
//! that stops being re-exported, a path that stops naming the same type, or
//! a snapshot that needs a cloneable error fails here. It also holds the
//! handle by value, clones retained snapshots, and supplies a custom factory.

use ortho_config::localizer::{
    BootHandle as HandleViaModule, BootLocalizer as BuilderViaModule,
    LocalizerBuildFailure as FailureViaModule, LocalizerBuildPhase as PhaseViaModule,
    LocalizerSelection as SelectionViaModule, LocalizerSnapshot as SnapshotViaModule,
    TerminalReason as ReasonViaModule,
};
use ortho_config::{
    BootHandle, BootLocalizer, FixedLocaleResolver, LanguageIdentifier, LocaleResolver, Localizer,
    LocalizerBuildFailure, LocalizerBuildPhase, LocalizerSelection, LocalizerSnapshot,
    NoOpLocalizer, TerminalReason, langid,
};
use std::sync::Arc;

/// An error that deliberately does not implement `Clone`.
struct ExternalError;

/// A callable shaped like the documented factory.
fn custom_factory(requested: &LanguageIdentifier) -> Result<LocalizerSelection, ExternalError> {
    if requested.language.as_str() == "xx" {
        return Err(ExternalError);
    }
    let localizer: Arc<dyn Localizer> = Arc::new(NoOpLocalizer::new());
    Ok(LocalizerSelection::new(localizer, langid!("en")))
}

/// A custom factory that always fails, to exercise the failure-report path.
fn failing_factory(
    _requested: &LanguageIdentifier,
) -> Result<LocalizerSelection, ExternalError> {
    Err(ExternalError)
}

/// Build through the module path and keep the handle generic.
fn build_with<F, E>(resolver: Arc<dyn LocaleResolver>, factory: F) -> HandleViaModule<F, E>
where
    F: Fn(&LanguageIdentifier) -> Result<LocalizerSelection, E>,
{
    let builder: BuilderViaModule<F> = BootLocalizer::new(resolver, factory);
    builder.build()
}

fn main() {
    let resolver: Arc<dyn LocaleResolver> = Arc::new(FixedLocaleResolver::new(langid!("en-GB")));

    // Both paths name the same builder, and the handle is accepted by both.
    let builder: BootLocalizer<_> = BootLocalizer::new(resolver, custom_factory);
    let handle: BootHandle<_, ExternalError> = builder.build();
    let _: &LocalizerSnapshot<ExternalError> = handle.snapshot();
    handle.complete_terminal(TerminalReason::Help);

    // A closure works as a custom factory and a boot snapshot can be cloned.
    let resolver: Arc<dyn LocaleResolver> = Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
    let closure_handle = build_with(resolver, |locale: &LanguageIdentifier| {
        let localizer: Arc<dyn Localizer> = Arc::new(NoOpLocalizer::new());
        Ok::<LocalizerSelection, ExternalError>(LocalizerSelection::new(
            localizer,
            locale.clone(),
        ))
    });
    let retained: SnapshotViaModule<ExternalError> = closure_handle.snapshot().clone();
    let _: LocalizerSnapshot<ExternalError> = retained.clone();
    let _: Option<&LanguageIdentifier> = retained.effective_locale();
    let _: Option<Arc<LocalizerBuildFailure<ExternalError>>> = retained.build_failure();
    let _ = closure_handle.build_failed();
    closure_handle.complete_terminal(TerminalReason::Version);

    // Phase, reason and selection values are reachable through both paths.
    let _: LocalizerBuildPhase = PhaseViaModule::Boot;
    let _: LocalizerBuildPhase = LocalizerBuildPhase::Final;
    let _: TerminalReason = ReasonViaModule::Help;
    let selection = LocalizerSelection::new(Arc::new(NoOpLocalizer::new()), langid!("en"));
    let _: SelectionViaModule = selection;

    // A failure report clones as a shared handle without cloning the error.
    let resolver: Arc<dyn LocaleResolver> = Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
    let failed = BootLocalizer::new(resolver, failing_factory).build().finalize(None);
    let failure: Option<Arc<FailureViaModule<ExternalError>>> = failed.build_failure();
    let _: Option<Arc<LocalizerBuildFailure<ExternalError>>> = failure.clone();

    // Every terminal reason completes a live handle.
    for reason in [
        TerminalReason::Help,
        TerminalReason::Version,
        TerminalReason::ParseFailure,
        TerminalReason::ConfigurationFailure,
        TerminalReason::Other,
    ] {
        let resolver: Arc<dyn LocaleResolver> =
            Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
        BootLocalizer::new(resolver, custom_factory)
            .build()
            .complete_terminal(reason);
    }

    // Finalization returns a plain snapshot with no transition methods.
    let resolver: Arc<dyn LocaleResolver> = Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
    let final_snapshot: LocalizerSnapshot<ExternalError> = BootLocalizer::new(resolver, custom_factory)
        .build()
        .finalize(Some("fr-CA"));
    let _: SnapshotViaModule<ExternalError> = final_snapshot;
}
