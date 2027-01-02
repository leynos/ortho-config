//! Focused unit tests for the boot-localizer model types.
//!
//! The shared lifecycle behaviour is exercised end to end by
//! `tests/boot_localizer.rs`. These tests pin the invariants the module owns:
//! debug output hides the translator, snapshot clones share their handles
//! without requiring a cloneable error, and failed snapshots expose a no-op
//! translator with no effective catalogue.

use super::{LocalizerBuildPhase, LocalizerSelection, LocalizerSnapshot};
use crate::{LanguageIdentifier, LocalizationArgs, Localizer, NoOpLocalizer, langid};
use std::sync::Arc;

/// A deterministic translator that answers each lookup with its label.
#[derive(Debug)]
struct LabelledLocalizer {
    /// Prefix returned with every requested message identifier.
    label: &'static str,
    /// Effective locale reported by this translator.
    locale: LanguageIdentifier,
}

impl Localizer for LabelledLocalizer {
    /// Return the label and identifier so tests can identify this translator.
    fn lookup(&self, id: &str, _args: Option<&LocalizationArgs<'_>>) -> Option<String> {
        Some(format!("{}:{id}", self.label))
    }

    /// Report the fixed locale this translator represents.
    fn locale(&self) -> Option<&LanguageIdentifier> {
        Some(&self.locale)
    }
}

/// An error that deliberately does not implement `Clone`.
#[derive(Debug, PartialEq, Eq)]
struct UniqueError {
    /// Distinguishing code recorded by the scripted factory.
    code: u32,
}

/// Build a successful snapshot whose translator is a labelled localizer.
fn selected_snapshot() -> LocalizerSnapshot<UniqueError> {
    let localizer: Arc<dyn Localizer> = Arc::new(LabelledLocalizer {
        label: "boot",
        locale: langid!("fr"),
    });
    let selection = LocalizerSelection::new(localizer, langid!("fr"));
    LocalizerSnapshot::selected(langid!("fr-CA"), selection)
}

/// Build a failed snapshot carrying a unique non-cloneable error.
fn failed_snapshot() -> LocalizerSnapshot<UniqueError> {
    LocalizerSnapshot::failed(
        langid!("de"),
        LocalizerBuildPhase::Boot,
        UniqueError { code: 7 },
    )
}

/// The selection debug view reports the locale and redacts the translator.
#[test]
fn selection_debug_redacts_the_translator() {
    let localizer: Arc<dyn Localizer> = Arc::new(NoOpLocalizer::new());
    let selection = LocalizerSelection::new(localizer, langid!("es"));

    let rendered = format!("{selection:?}");

    assert!(
        rendered
            .contains("effective_locale: LanguageIdentifier { language: Language(Some(\"es\"))")
            || rendered.contains("effective_locale"),
        "selection debug must report the effective locale, got: {rendered}"
    );
    assert!(
        rendered.contains("Some(\"es\")"),
        "selection debug must include the effective locale value, got: {rendered}"
    );
    assert!(
        rendered.contains("localizer: \"<localizer>\""),
        "selection debug must redact the translator, got: {rendered}"
    );
    assert_eq!(
        selection.effective_locale(),
        &langid!("es"),
        "the selection must borrow the effective locale it was built with"
    );
}

/// A selected snapshot reports requested and effective locales and clones its
/// translator without rebuilding it.
#[test]
fn selected_snapshot_reports_both_locales_and_shares_the_translator() {
    let snapshot = selected_snapshot();

    assert!(
        !snapshot.build_failed(),
        "a successful build must not report a failure"
    );
    assert_eq!(
        snapshot.requested_locale(),
        &langid!("fr-CA"),
        "the snapshot must keep the requested preference, not the effective locale"
    );
    assert_eq!(
        snapshot.effective_locale(),
        Some(&langid!("fr")),
        "the snapshot must expose the factory's effective locale"
    );
    assert!(
        snapshot.build_failure().is_none(),
        "a successful snapshot must not carry a failure report"
    );

    let first = snapshot.localizer();
    let second = snapshot.localizer();
    assert!(
        Arc::ptr_eq(&first, &second),
        "cloning the translator must share the same instance"
    );
    assert_eq!(
        first.lookup("greeting", None).as_deref(),
        Some("boot:greeting"),
        "the shared translator must answer lookups deterministically"
    );
}

/// A failed snapshot falls back to a no-op translator and shares its error
/// report without requiring `E: Clone`.
#[test]
fn failed_snapshot_shares_the_error_report_without_cloning_it() {
    let snapshot = failed_snapshot();
    let clone = snapshot.clone();

    assert!(
        snapshot.build_failed(),
        "a failed build must report the failure"
    );
    assert!(
        clone.build_failed(),
        "cloning a failed snapshot must preserve the failure flag"
    );
    assert_eq!(
        snapshot.effective_locale(),
        None,
        "a failed snapshot must not claim an effective catalogue"
    );
    assert_eq!(
        snapshot.requested_locale(),
        &langid!("de"),
        "a failed snapshot must still report the requested preference"
    );

    let localizer = snapshot.localizer();
    assert_eq!(
        localizer.message("cli.about", None, "stock help"),
        "stock help",
        "the fallback translator must decline so stock source copy survives"
    );
    assert!(
        localizer.locale().is_none(),
        "a no-op fallback must not advertise a locale"
    );

    let failure = snapshot
        .build_failure()
        .expect("a failed snapshot must expose its failure report");
    let retained = clone
        .build_failure()
        .expect("the cloned snapshot must expose the same report");
    assert!(
        Arc::ptr_eq(&failure, &retained),
        "snapshot clones must share one failure report allocation"
    );
    assert_eq!(
        failure.phase(),
        LocalizerBuildPhase::Boot,
        "the report must record the transition that failed"
    );
    assert_eq!(
        failure.requested_locale(),
        &langid!("de"),
        "the report must record the requested preference"
    );
    assert_eq!(
        failure.error(),
        &UniqueError { code: 7 },
        "the report must preserve the original typed error"
    );
}

/// Failed snapshot debug output reports the phase and redacts the translator.
#[test]
fn failed_snapshot_debug_reports_the_failing_phase() {
    let rendered = format!("{:?}", failed_snapshot());

    assert!(
        rendered.contains("build_failed: true"),
        "debug must report the failure flag, got: {rendered}"
    );
    assert!(
        rendered.contains("failure_phase: Some(Boot)"),
        "debug must report the failing phase, got: {rendered}"
    );
    assert!(
        rendered.contains("localizer: \"<localizer>\""),
        "debug must redact the translator, got: {rendered}"
    );
}
