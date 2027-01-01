//! Override handling distinct from catalogue construction failures.
//!
//! Absent and blank overrides fall back silently; an unparsable override
//! warns once through `locale.override_rejected`; a factory failure produces
//! a shared failure report and no telemetry payload. Each trace is compared
//! as a whole so an added field or a misclassified failure fails here.

use super::capture::assert_no_input_leaked;
use super::support::{
    ScopedCapture, ScriptedFactory, event_pairs, override_rejected_event, scoped_capture,
    scripted_factory,
};
use googletest::prelude::{assert_that, eq};
use ortho_config::{
    BootLocalizer, FixedLocaleResolver, LocaleResolver, LocalizerBuildPhase, langid,
};
use pretty_assertions::assert_eq;
use rstest::rstest;
use std::sync::Arc;

/// Text that cannot be a language tag, used to trace input leakage.
const SENTINEL: &str = "sentinel!value";

/// Build a fixed boot resolver as the shared trait object the builder takes.
fn fixed_resolver() -> Arc<dyn LocaleResolver> {
    Arc::new(FixedLocaleResolver::new(langid!("en-GB")))
}

/// Script a successful boot and final build for the fixed resolver.
fn script_successes(factory: &ScriptedFactory) {
    factory.succeed("boot", langid!("en"));
    factory.succeed("final", langid!("en"));
}

/// Absent and blank overrides resolve to the boot locale without a warning.
#[rstest]
#[case::absent(None)]
#[case::blank(Some("   \t "))]
fn absent_and_blank_overrides_fall_back_silently(
    #[case] explicit: Option<&str>,
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
) {
    script_successes(&scripted_factory);
    let (result, captured) = scoped_capture.during(|| {
        BootLocalizer::new(fixed_resolver(), scripted_factory.factory())
            .build()
            .finalize(explicit)
    });

    assert_eq!(
        result.requested_locale(),
        &langid!("en-GB"),
        "absent and blank overrides must fall back to the configured locale"
    );
    assert_eq!(
        result.effective_locale(),
        Some(&langid!("en")),
        "the final build must report its effective locale"
    );
    assert_that!(result.build_failed(), eq(false));
    assert_eq!(
        event_pairs(&captured),
        Vec::new(),
        "absent and blank overrides must not emit warning events"
    );
    assert_eq!(
        scripted_factory.requests(),
        vec![langid!("en-GB"), langid!("en-GB")],
        "both transitions must still build once each"
    );
}

/// A rejected override warns once, leaks no text and is not treated as a
/// construction failure.
#[rstest]
fn rejected_override_warns_once_and_is_not_a_construction_failure(
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
) {
    script_successes(&scripted_factory);
    let (result, captured) = scoped_capture.during(|| {
        BootLocalizer::new(fixed_resolver(), scripted_factory.factory())
            .build()
            .finalize(Some(SENTINEL))
    });

    assert_eq!(
        result.requested_locale(),
        &langid!("en-GB"),
        "a rejected override must keep the configured locale"
    );
    assert_eq!(
        result.effective_locale(),
        Some(&langid!("en")),
        "a rejected override must still use the fallback build"
    );
    assert_that!(
        result.build_failed(),
        eq(false),
        "a rejected override alone must not fail the build"
    );
    assert!(
        result.build_failure().is_none(),
        "a rejected override must not create a failure report"
    );
    assert_eq!(
        event_pairs(&captured),
        vec![override_rejected_event()],
        "the whole trace must be exactly one override-rejected warning"
    );
    assert_no_input_leaked(&captured, SENTINEL);
}

/// A rejected override and a factory failure are tracked by different
/// signals: the warning remains in the trace while the typed report is only
/// in the snapshot.
#[rstest]
fn construction_failure_is_distinct_from_a_rejected_override(
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
) {
    scripted_factory.succeed("boot", langid!("en"));
    scripted_factory.fail(303);
    let (rejected_result, rejected_capture) = scoped_capture.during(|| {
        BootLocalizer::new(fixed_resolver(), scripted_factory.factory())
            .build()
            .finalize(Some(SENTINEL))
    });
    let absent_factory = ScriptedFactory::new();
    absent_factory.succeed("boot", langid!("en"));
    absent_factory.fail(404);
    let (absent_result, absent_capture) = scoped_capture.during(|| {
        BootLocalizer::new(fixed_resolver(), absent_factory.factory())
            .build()
            .finalize(None)
    });

    assert_eq!(
        event_pairs(&rejected_capture),
        vec![override_rejected_event()],
        "the rejected override warning must coexist with a construction failure"
    );
    assert_eq!(
        event_pairs(&absent_capture),
        Vec::new(),
        "an absent override must not turn a construction failure into a warning"
    );
    for (snapshot, code) in [(&rejected_result, 303_u32), (&absent_result, 404_u32)] {
        assert_that!(
            snapshot.build_failed(),
            eq(true),
            "the construction failure must be reported on the snapshot"
        );
        assert_eq!(
            snapshot.effective_locale(),
            None,
            "a failed construction must expose no effective catalogue"
        );
        let failure = snapshot
            .build_failure()
            .expect("a construction failure must supply a shared report");
        assert_eq!(
            failure.phase(),
            LocalizerBuildPhase::Final,
            "the report must name the final phase"
        );
        assert_eq!(
            failure.requested_locale(),
            &langid!("en-GB"),
            "the report must name the requested preference"
        );
        assert_eq!(
            failure.error().code,
            code,
            "the report must preserve the original typed error"
        );
    }
    assert_no_input_leaked(&rejected_capture, SENTINEL);
    assert_no_input_leaked(&absent_capture, "UniqueError");
    assert_no_input_leaked(&absent_capture, "404");
}
