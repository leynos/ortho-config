//! Boot/final outcome matrix for the two-phase localizer lifecycle.
//!
//! Each case crosses one boot outcome with one final outcome under an
//! unchanged and a changed preference, asserting requested and effective
//! locales, failure identity, stock fallback, fresh builds and exact traces.

use super::support::{
    RecordingResolverHandle, ResolverCall, ScopedCapture, ScriptedFactory, UniqueError,
    event_pairs, recording_resolver, scoped_capture, scripted_factory, unique_error,
};
use googletest::prelude::{assert_that, eq};
use ortho_config::{
    BootLocalizer, LanguageIdentifier, LocalizerBuildPhase, LocalizerSnapshot, langid,
};
use pretty_assertions::assert_eq;
use rstest::rstest;
use std::sync::Arc;

/// Whether a factory invocation succeeds or fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The factory returns a deterministic translator.
    Success,
    /// The factory returns a unique non-cloneable error.
    Failure,
}

impl Outcome {
    /// Whether this outcome reports a failed build.
    const fn failed(self) -> bool {
        matches!(self, Self::Failure)
    }
}

/// Whether the merged preference changes between boot and finalization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreferenceShift {
    /// The final requested locale equals the boot locale.
    Unchanged,
    /// The final requested locale differs from the boot locale.
    Changed,
}

/// Return the requested locales for a shift.
const fn locales(shift: PreferenceShift) -> (LanguageIdentifier, LanguageIdentifier) {
    match shift {
        PreferenceShift::Unchanged => (langid!("en-GB"), langid!("en-GB")),
        PreferenceShift::Changed => (langid!("en-GB"), langid!("fr-FR")),
    }
}

/// Append one boot or final outcome to the scripted factory.
fn script_outcome(factory: &ScriptedFactory, outcome: Outcome, label: &'static str) {
    match outcome {
        Outcome::Success => factory.succeed(label, langid!("fr")),
        Outcome::Failure => factory.fail(41),
    }
}

/// Assert a snapshot's outcome-specific surface.
fn assert_snapshot_outcome(
    snapshot: &LocalizerSnapshot<UniqueError>,
    outcome: Outcome,
    phase: LocalizerBuildPhase,
    requested: &LanguageIdentifier,
) {
    assert_eq!(
        snapshot.requested_locale(),
        requested,
        "the snapshot must report the requested preference, not the catalogue locale"
    );
    assert_that!(
        snapshot.build_failed(),
        eq(outcome.failed()),
        "the failure flag must describe this snapshot's own build"
    );
    match outcome {
        Outcome::Success => assert_successful_snapshot(snapshot),
        Outcome::Failure => assert_failed_snapshot(snapshot, phase, requested),
    }
}

/// Assert the surface of a successful snapshot.
fn assert_successful_snapshot(snapshot: &LocalizerSnapshot<UniqueError>) {
    assert_eq!(
        snapshot.effective_locale(),
        Some(&langid!("fr")),
        "the snapshot must expose the factory-supplied effective locale"
    );
    assert!(
        snapshot.build_failure().is_none(),
        "a successful snapshot must not carry a failure report"
    );
}

/// Assert the surface of a failed snapshot and its shared report.
fn assert_failed_snapshot(
    snapshot: &LocalizerSnapshot<UniqueError>,
    phase: LocalizerBuildPhase,
    requested: &LanguageIdentifier,
) {
    assert_eq!(
        snapshot.effective_locale(),
        None,
        "a failed snapshot must expose no effective catalogue"
    );
    let localizer = snapshot.localizer();
    assert_eq!(
        localizer.message("cli.about", None, "stock copy"),
        "stock copy",
        "the failed snapshot must fall back to source copy"
    );
    let Some(failure) = snapshot.build_failure() else {
        panic!("a failed build must expose a shared report, found none");
    };
    let Some(again) = snapshot.build_failure() else {
        panic!("re-reading the shared report must return the same handle");
    };
    assert!(
        Arc::ptr_eq(&failure, &again),
        "re-reading the failure report must share one allocation"
    );
    assert_eq!(
        failure.phase(),
        phase,
        "the report must name the failing phase"
    );
    assert_eq!(
        failure.requested_locale(),
        requested,
        "the report must record the requested preference"
    );
    assert_eq!(
        failure.error(),
        &UniqueError::new(41),
        "the report must preserve the original typed error"
    );
}

/// Every boot/final outcome combination under both preference shifts reports
/// consistent requested and effective values, failure identity and events.
#[rstest]
#[case::success_success_unchanged(Outcome::Success, Outcome::Success, PreferenceShift::Unchanged)]
#[case::success_success_changed(Outcome::Success, Outcome::Success, PreferenceShift::Changed)]
#[case::success_fail_unchanged(Outcome::Success, Outcome::Failure, PreferenceShift::Unchanged)]
#[case::success_fail_changed(Outcome::Success, Outcome::Failure, PreferenceShift::Changed)]
#[case::fail_success_unchanged(Outcome::Failure, Outcome::Success, PreferenceShift::Unchanged)]
#[case::fail_success_changed(Outcome::Failure, Outcome::Success, PreferenceShift::Changed)]
#[case::fail_fail_unchanged(Outcome::Failure, Outcome::Failure, PreferenceShift::Unchanged)]
#[case::fail_fail_changed(Outcome::Failure, Outcome::Failure, PreferenceShift::Changed)]
fn every_outcome_combination_reports_consistent_snapshots(
    #[case] boot: Outcome,
    #[case] final_outcome: Outcome,
    #[case] shift: PreferenceShift,
    scoped_capture: ScopedCapture,
) {
    let (boot_pref, merged_pref) = locales(shift);
    let resolver = RecordingResolverHandle::new(boot_pref.clone(), merged_pref.clone());
    let factory = ScriptedFactory::new();
    script_outcome(&factory, boot, "boot");
    script_outcome(&factory, final_outcome, "final");

    let (result, captured) = scoped_capture.during(|| {
        let handle = BootLocalizer::new(resolver.shared(), factory.factory()).build();
        assert_eq!(
            handle.snapshot().requested_locale(),
            &boot_pref,
            "build must capture the boot requested locale"
        );
        assert_that!(
            handle.build_failed(),
            eq(boot.failed()),
            "the handle must forward its snapshot's failure flag"
        );
        let boot_retained = handle.snapshot().clone();
        let final_snapshot = handle.finalize(None);
        (boot_retained, final_snapshot)
    });
    let (boot_retained, final_snapshot) = result;

    assert_snapshot_outcome(&boot_retained, boot, LocalizerBuildPhase::Boot, &boot_pref);
    assert_snapshot_outcome(
        &final_snapshot,
        final_outcome,
        LocalizerBuildPhase::Final,
        &merged_pref,
    );
    assert_eq!(
        event_pairs(&captured),
        Vec::new(),
        "completion must emit no events"
    );
    assert_eq!(
        factory.requests(),
        vec![boot_pref, merged_pref],
        "each transition must attempt exactly one build"
    );
    assert_eq!(
        resolver.calls(),
        vec![ResolverCall::Boot, ResolverCall::Merged(None)],
        "the stored resolver must answer each moment once"
    );
}

/// Retained translators stay stable, lookups repeat without rebuilding, and
/// the final translator is a fresh allocation.
#[rstest]
fn retained_translators_are_stable_and_lookups_do_not_rebuild(
    recording_resolver: RecordingResolverHandle,
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
) {
    scripted_factory.succeed("selected", langid!("fr"));
    scripted_factory.succeed("selected", langid!("fr"));
    let (result, captured) = scoped_capture.during(|| {
        let handle =
            BootLocalizer::new(recording_resolver.shared(), scripted_factory.factory()).build();
        let boot_localizer = handle.snapshot().localizer();
        let boot_snapshot = handle.snapshot().clone();
        let final_snapshot = handle.finalize(None);
        (boot_localizer, boot_snapshot, final_snapshot)
    });
    let (boot_localizer, boot_snapshot, final_snapshot) = result;
    let final_localizer = final_snapshot.localizer();

    assert!(
        !Arc::ptr_eq(&boot_localizer, &final_localizer),
        "finalization must create a fresh translator allocation"
    );
    for attempt in 0..3 {
        assert_eq!(
            boot_localizer.lookup("greeting", None).as_deref(),
            Some("selected:greeting"),
            "boot lookup {attempt} must use the retained translator"
        );
        assert_eq!(
            final_localizer.lookup("greeting", None).as_deref(),
            Some("selected:greeting"),
            "final lookup {attempt} must use the final translator"
        );
    }
    assert_eq!(
        boot_snapshot.requested_locale(),
        &langid!("en-GB"),
        "the retained boot snapshot must keep its boot preference"
    );
    assert_eq!(
        scripted_factory.requests(),
        vec![langid!("en-GB"), langid!("fr-FR")],
        "repeated lookups must not add factory invocations"
    );
    assert_eq!(
        event_pairs(&captured),
        Vec::new(),
        "a finalized handle must not warn"
    );
}

/// Failed builds never reuse a prior translator, and a later lifecycle
/// recovers through the same factory.
#[rstest]
fn failed_final_build_does_not_reuse_boot_and_a_later_lifecycle_recovers(
    recording_resolver: RecordingResolverHandle,
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
    unique_error: UniqueError,
) {
    scripted_factory.succeed("boot", langid!("fr"));
    scripted_factory.fail_with(unique_error);
    scripted_factory.succeed("recovered-boot", langid!("fr"));
    scripted_factory.succeed("recovered-final", langid!("fr"));
    let (result, _captured) = scoped_capture.during(|| {
        let handle =
            BootLocalizer::new(recording_resolver.shared(), scripted_factory.factory()).build();
        let boot_localizer = handle.snapshot().localizer();
        let failed_final = handle.finalize(None);
        let recovered = BootLocalizer::new(recording_resolver.shared(), scripted_factory.factory())
            .build()
            .finalize(None);
        (boot_localizer, failed_final, recovered)
    });
    let (boot_localizer, failed_final, recovered) = result;

    assert_eq!(
        boot_localizer.lookup("id", None).as_deref(),
        Some("boot:id"),
        "the retained boot translator must stay intact after a failed final build"
    );
    assert!(
        failed_final.build_failed(),
        "a failed final build must report failure"
    );
    assert_eq!(
        failed_final.localizer().lookup("id", None),
        None,
        "a failed final build must not reuse the boot translator"
    );
    let failure = failed_final
        .build_failure()
        .expect("the final failure report must be retained");
    assert_eq!(
        failure.phase(),
        LocalizerBuildPhase::Final,
        "the report must name the final phase"
    );
    assert_eq!(
        failure.error(),
        &UniqueError::new(41),
        "the report must preserve the fixture's unique error"
    );
    assert_eq!(
        recovered.localizer().lookup("id", None).as_deref(),
        Some("recovered-final:id"),
        "recovery must produce the new deterministic translator"
    );
}
