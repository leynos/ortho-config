//! Terminal completion, abandonment and unwind coverage.
//!
//! A live boot handle must be completed explicitly: terminal outcomes are
//! silent and build nothing, ordinary abandonment warns exactly once with a
//! fixed payload, and unwinding while pending or inside the final callback
//! suppresses the warning.

use super::capture::assert_no_input_leaked;
use super::support::{
    RecordingResolverHandle, ResolverCall, ScopedCapture, ScriptedFactory, abandoned_event,
    event_pairs, scoped_capture, scripted_factory,
};
use ortho_config::{BootLocalizer, TerminalReason, langid};
use pretty_assertions::assert_eq;
use rstest::rstest;

/// Every terminal reason completes a live handle silently after either boot
/// outcome, without asking the merged moment or rebuilding.
#[rstest]
#[case::help_after_success(TerminalReason::Help, true)]
#[case::version_after_success(TerminalReason::Version, true)]
#[case::parse_failure_after_success(TerminalReason::ParseFailure, true)]
#[case::config_failure_after_success(TerminalReason::ConfigurationFailure, true)]
#[case::other_after_success(TerminalReason::Other, true)]
#[case::help_after_failure(TerminalReason::Help, false)]
#[case::version_after_failure(TerminalReason::Version, false)]
#[case::parse_failure_after_failure(TerminalReason::ParseFailure, false)]
#[case::config_failure_after_failure(TerminalReason::ConfigurationFailure, false)]
#[case::other_after_failure(TerminalReason::Other, false)]
fn every_terminal_reason_is_silent_after_both_boot_outcomes(
    #[case] reason: TerminalReason,
    #[case] boot_succeeded: bool,
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
) {
    if boot_succeeded {
        scripted_factory.succeed("boot", langid!("fr"));
    } else {
        scripted_factory.fail(11);
    }
    let resolver = RecordingResolverHandle::new(langid!("en-GB"), langid!("fr-FR"));
    let ((), captured) = scoped_capture.during(|| {
        let handle = BootLocalizer::new(resolver.shared(), scripted_factory.factory()).build();
        assert_eq!(
            handle.snapshot().requested_locale(),
            &langid!("en-GB"),
            "the boot snapshot must exist before terminal completion"
        );
        handle.complete_terminal(reason);
    });

    assert_eq!(
        scripted_factory.requests(),
        vec![langid!("en-GB")],
        "terminal completion must not attempt another build"
    );
    assert_eq!(
        resolver.calls(),
        vec![ResolverCall::Boot],
        "terminal completion must not ask the merged moment"
    );
    assert_eq!(
        event_pairs(&captured),
        Vec::new(),
        "terminal completion must not look like abandonment"
    );
}

/// Dropping a live handle warns once, with no varying payload and no extra
/// build, even when the boot build failed with a unique error.
#[rstest]
fn ordinary_abandonment_warns_once_without_payload(
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
) {
    scripted_factory.fail(424_242);
    let resolver = RecordingResolverHandle::new(langid!("en-GB"), langid!("fr-FR"));
    let ((), captured) = scoped_capture.during(|| {
        let handle = BootLocalizer::new(resolver.shared(), scripted_factory.factory()).build();
        let retained = handle.snapshot().clone();
        assert!(
            retained.build_failed(),
            "the failed boot snapshot must exist before abandonment"
        );
        drop(handle);
        drop(retained);
    });

    assert_eq!(
        event_pairs(&captured),
        vec![abandoned_event()],
        "ordinary abandonment must emit exactly the fixed warning"
    );
    assert_eq!(
        scripted_factory.requests(),
        vec![langid!("en-GB")],
        "dropping the handle must not build again"
    );
    assert_no_input_leaked(&captured, "424242");
    assert_no_input_leaked(&captured, "UniqueError");
    assert_no_input_leaked(&captured, "en-GB");
}

/// The same collector sees zero missed events for completed handles and one
/// for ordinary abandonment.
#[rstest]
fn same_collector_contrasts_completion_with_abandonment(
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
) {
    scripted_factory.succeed("boot", langid!("fr"));
    scripted_factory.succeed("final", langid!("fr"));
    let resolver = RecordingResolverHandle::new(langid!("en-GB"), langid!("fr-FR"));
    let (completed, completed_capture) = scoped_capture.during(|| {
        BootLocalizer::new(resolver.shared(), scripted_factory.factory())
            .build()
            .finalize(None)
    });
    assert_eq!(
        completed.requested_locale(),
        &langid!("fr-FR"),
        "the completion route must return a final snapshot"
    );

    let abandoned_resolver = RecordingResolverHandle::new(langid!("en-GB"), langid!("fr-FR"));
    let ((), abandoned_capture) = scoped_capture.during(|| {
        let handle =
            BootLocalizer::new(abandoned_resolver.shared(), scripted_factory.factory()).build();
        drop(handle);
    });

    assert_eq!(
        event_pairs(&completed_capture),
        Vec::new(),
        "the same collector must see zero missed events for shared completion"
    );
    assert_eq!(
        event_pairs(&abandoned_capture),
        vec![abandoned_event()],
        "the same collector must see exactly one event for ordinary abandonment"
    );
}

/// Unwinding while a live handle is pending suppresses the abandonment
/// warning.
#[cfg(panic = "unwind")]
#[rstest]
fn unwinding_with_a_live_handle_suppresses_the_missed_event(
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
) {
    scripted_factory.succeed("boot", langid!("fr"));
    let resolver = RecordingResolverHandle::new(langid!("en-GB"), langid!("fr-FR"));
    let (outcome, captured) = scoped_capture.during(|| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let handle = BootLocalizer::new(resolver.shared(), scripted_factory.factory()).build();
            assert!(
                !handle.build_failed(),
                "the live handle must exist before the deliberate panic"
            );
            panic!("deliberate unwind while the boot handle is live");
        }))
    });

    assert!(
        outcome.is_err(),
        "the deliberate panic must unwind and be caught by the test"
    );
    assert_eq!(
        event_pairs(&captured),
        Vec::new(),
        "unwinding must suppress the missed-completion warning"
    );
    assert_eq!(
        scripted_factory.requests(),
        vec![langid!("en-GB")],
        "unwinding must not add a build"
    );
}

/// A panicking final factory callback unwinds cleanly without a false
/// abandonment warning after the guard was disarmed.
#[cfg(panic = "unwind")]
#[rstest]
fn panicking_final_callback_unwinds_without_abandonment(
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
) {
    scripted_factory.succeed("boot", langid!("fr"));
    scripted_factory.panics();
    let resolver = RecordingResolverHandle::new(langid!("en-GB"), langid!("fr-FR"));
    let (outcome, captured) = scoped_capture.during(|| {
        let handle = BootLocalizer::new(resolver.shared(), scripted_factory.factory()).build();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle.finalize(None)))
    });

    assert!(
        outcome.is_err(),
        "the panicking final callback must unwind and be caught by the test"
    );
    assert_eq!(
        resolver.calls(),
        vec![ResolverCall::Boot, ResolverCall::Merged(None)],
        "the panicking finalization must still have asked the merged moment once"
    );
    assert_eq!(
        scripted_factory.requests(),
        vec![langid!("en-GB"), langid!("fr-FR")],
        "the panicking callback must have been invoked once for the final build"
    );
    assert_eq!(
        event_pairs(&captured),
        Vec::new(),
        "a panicking final callback must not look like abandonment"
    );
}
