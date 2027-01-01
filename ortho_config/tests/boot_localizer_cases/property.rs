//! Property coverage for clone, lookup and release schedules.
//!
//! A generated schedule of zero to 32 operations clones retained translators,
//! looks them up and drops clones, then chooses one completion disposition.
//! The test compares observed lookup results, factory requests and the event
//! trace against a small reference model. A stale failure flag, an extra
//! same-locale build or an always-silent guard each breaks the comparison.

use super::support::{
    RecordingResolverHandle, ScriptedFactory, UniqueError, abandoned_event, event_pairs,
};
use ortho_config::{
    BootHandle, BootLocalizer, LanguageIdentifier, Localizer, LocalizerSelection, TerminalReason,
    langid,
};
use pretty_assertions::assert_eq;
use proptest::prelude::*;
use std::collections::BTreeMap;
use std::sync::Arc;
use tracing::Level;

/// One generated operation on retained translators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    /// Clone the most recently retained translator.
    Clone,
    /// Look up a message through the most recently retained translator.
    Lookup,
    /// Release the most recently retained clone, when more than one exists.
    Release,
    /// Release every retained clone except one.
    ReleaseAll,
}

/// The disposition chosen for the live handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Disposition {
    /// Finalize through the stored resolver.
    Finalize,
    /// Finalize through a replacement resolver.
    FinalizeWith,
    /// Complete for a terminal outcome.
    Terminate(TerminalReason),
    /// Drop the live handle pending completion.
    Abandon,
}

/// One generated schedule and its scripted outcomes.
#[derive(Debug, Clone)]
struct Plan {
    /// Operations applied to retained translators after the boot snapshot.
    ops: Vec<Op>,
    /// Whether the boot build fails.
    boot_failed: bool,
    /// Whether the final build fails.
    final_failed: bool,
    /// How the handle is completed.
    disposition: Disposition,
}

/// Strategy for one operation.
fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        Just(Op::Clone),
        Just(Op::Lookup),
        Just(Op::Release),
        Just(Op::ReleaseAll),
    ]
}

/// Strategy for a terminal reason.
fn reason_strategy() -> impl Strategy<Value = TerminalReason> {
    prop_oneof![
        Just(TerminalReason::Help),
        Just(TerminalReason::Version),
        Just(TerminalReason::ParseFailure),
        Just(TerminalReason::ConfigurationFailure),
        Just(TerminalReason::Other),
    ]
}

/// Strategy for a disposition.
fn disposition_strategy() -> impl Strategy<Value = Disposition> {
    prop_oneof![
        Just(Disposition::Finalize),
        Just(Disposition::FinalizeWith),
        reason_strategy().prop_map(Disposition::Terminate),
        Just(Disposition::Abandon),
    ]
}

/// Strategy for a complete plan.
fn plan_strategy() -> impl Strategy<Value = Plan> {
    (
        proptest::collection::vec(op_strategy(), 0..=32),
        any::<bool>(),
        any::<bool>(),
        disposition_strategy(),
    )
        .prop_map(|(ops, boot_failed, final_failed, disposition)| Plan {
            ops,
            boot_failed,
            final_failed,
            disposition,
        })
}

/// What the reference model predicts the schedule will observe.
struct Prediction {
    /// Lookup results in order, `None` when the active translator was a no-op.
    lookups: Vec<Option<String>>,
    /// Whether the final snapshot exists and whether it failed.
    final_failed: Option<bool>,
    /// Requests the factory must observe, in order.
    requests: Vec<LanguageIdentifier>,
    /// Whether exactly one abandonment warning is expected.
    abandoned: bool,
}

/// Script the chosen build outcomes.
fn script_plan(factory: &ScriptedFactory, plan: &Plan) {
    if plan.boot_failed {
        factory.fail(1);
    } else {
        factory.succeed("boot", langid!("fr"));
    }
    if plan.final_failed {
        factory.fail(2);
    } else {
        factory.succeed("final", langid!("fr"));
    }
}

/// Apply the generated operations, returning lookups observed by the test
/// and the surviving retained translator.
fn apply_ops(
    ops: &[Op],
    initial: &Arc<dyn Localizer>,
) -> (Vec<Option<String>>, Arc<dyn Localizer>) {
    let mut stack: Vec<Arc<dyn Localizer>> = vec![Arc::clone(initial)];
    let mut lookups = Vec::new();
    for op in ops {
        match op {
            Op::Clone => {
                let top = stack.last().map_or_else(|| Arc::clone(initial), Arc::clone);
                stack.push(top);
            }
            Op::Lookup => {
                let top = stack.last().map_or_else(|| Arc::clone(initial), Arc::clone);
                lookups.push(top.lookup("probe", None));
            }
            Op::Release => {
                if stack.len() > 1 {
                    let popped = stack.pop();
                    drop(popped);
                }
            }
            Op::ReleaseAll => {
                while stack.len() > 1 {
                    let popped = stack.pop();
                    drop(popped);
                }
            }
        }
    }
    let surviving = stack.pop().unwrap_or_else(|| Arc::clone(initial));
    (lookups, surviving)
}

/// Predict the observed trace and final outcome from the plan alone.
fn predict(plan: &Plan) -> Prediction {
    let boot_succeeded = !plan.boot_failed;
    let lookups = plan
        .ops
        .iter()
        .filter(|op| **op == Op::Lookup)
        .map(|_| boot_succeeded.then(|| "boot:probe".to_owned()))
        .collect();
    let final_failed = match plan.disposition {
        Disposition::Finalize | Disposition::FinalizeWith => Some(plan.final_failed),
        Disposition::Terminate(_) | Disposition::Abandon => None,
    };
    let requests = match plan.disposition {
        Disposition::Finalize => vec![langid!("en-GB"), langid!("fr-FR")],
        Disposition::FinalizeWith => vec![langid!("en-GB"), langid!("de-DE")],
        Disposition::Terminate(_) | Disposition::Abandon => vec![langid!("en-GB")],
    };
    let abandoned = plan.disposition == Disposition::Abandon;
    Prediction {
        lookups,
        final_failed,
        requests,
        abandoned,
    }
}

/// Assert the captured trace matches the prediction.
fn assert_trace(
    captured: &[(Level, BTreeMap<String, String>)],
    abandoned: bool,
) -> Result<(), TestCaseError> {
    let expected = if abandoned {
        vec![abandoned_event()]
    } else {
        Vec::new()
    };
    prop_assert_eq!(
        captured,
        expected,
        "the event trace must match the chosen disposition"
    );
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// Generated schedules agree with the reference model and trace rules.
    #[test]
    fn clone_lookup_release_schedules_match_the_reference_model(plan in plan_strategy()) {
        check_plan(&plan)?;
    }
}

/// What one schedule observed for comparison with the reference model.
struct Observations {
    /// Lookup results gathered while applying the generated operations.
    lookups: Vec<Option<String>>,
    /// Lookup result from the surviving retained clone after the disposition.
    surviving_lookup: Option<String>,
    /// Lookup result from the originally retained snapshot clone.
    retained_lookup: Option<String>,
    /// Whether the final snapshot failed, when one was produced.
    final_failed: Option<bool>,
    /// Requests the factory recorded, in order.
    requests: Vec<LanguageIdentifier>,
    /// Events the scoped collector recorded.
    captured: Vec<(Level, BTreeMap<String, String>)>,
}

/// Execute one generated schedule and assert it against the reference model.
fn check_plan(plan: &Plan) -> Result<(), TestCaseError> {
    let prediction = predict(plan);
    let resolver = RecordingResolverHandle::new(langid!("en-GB"), langid!("fr-FR"));
    let replacement = RecordingResolverHandle::new(langid!("es-ES"), langid!("de-DE"));
    let factory = ScriptedFactory::new();
    script_plan(&factory, plan);

    let observed = execute_plan(plan, &resolver, &replacement, &factory)?;
    prop_assert_eq!(
        &observed.lookups,
        &prediction.lookups,
        "generated lookups must match the reference model"
    );
    prop_assert_eq!(
        observed.final_failed,
        prediction.final_failed,
        "the final outcome must match the chosen disposition"
    );
    let expected_surviving = if plan.boot_failed {
        None
    } else {
        Some("boot:probe".to_owned())
    };
    prop_assert_eq!(
        &observed.surviving_lookup,
        &expected_surviving,
        "a surviving clone must keep the boot translator's translation"
    );
    prop_assert_eq!(
        &observed.retained_lookup,
        &expected_surviving,
        "the originally retained snapshot clone must survive the disposition"
    );
    prop_assert_eq!(
        observed.requests,
        prediction.requests,
        "each transition must attempt exactly one build of the expected locale"
    );
    assert_trace(&observed.captured, prediction.abandoned)
}

/// Drive the lifecycle for one plan and collect its observations.
fn execute_plan(
    plan: &Plan,
    resolver: &RecordingResolverHandle,
    replacement: &RecordingResolverHandle,
    factory: &ScriptedFactory,
) -> Result<Observations, TestCaseError> {
    let (result, captured) = super::capture::capture_during(|| -> Result<_, TestCaseError> {
        let handle = BootLocalizer::new(resolver.shared(), factory.factory()).build();
        prop_assert_eq!(
            handle.build_failed(),
            plan.boot_failed,
            "the handle's failure flag must match the boot outcome"
        );
        let initial = handle.snapshot().localizer();
        let retained = handle.snapshot().clone();
        let (lookups, surviving) = apply_ops(&plan.ops, &initial);
        let final_failed = finish_handle(plan, handle, replacement)?;
        Ok((lookups, surviving, retained, final_failed))
    });
    let (lookups, surviving, retained, final_failed) = result?;
    Ok(Observations {
        lookups,
        surviving_lookup: surviving.lookup("probe", None),
        retained_lookup: retained.localizer().lookup("probe", None),
        final_failed,
        requests: factory.requests(),
        captured: event_pairs(&captured),
    })
}

/// Apply the plan's chosen disposition to the live handle.
fn finish_handle(
    plan: &Plan,
    handle: BootHandle<
        impl Fn(&LanguageIdentifier) -> Result<LocalizerSelection, UniqueError> + 'static,
        UniqueError,
    >,
    replacement: &RecordingResolverHandle,
) -> Result<Option<bool>, TestCaseError> {
    match plan.disposition {
        Disposition::Finalize => {
            let snapshot = handle.finalize(None);
            prop_assert_eq!(
                snapshot.build_failure().is_none(),
                !plan.final_failed,
                "the final snapshot's failure report must match the outcome"
            );
            Ok(Some(snapshot.build_failed()))
        }
        Disposition::FinalizeWith => {
            let snapshot = handle.finalize_with(replacement.shared(), Some("fr-CA"));
            prop_assert_eq!(
                snapshot.build_failure().is_none(),
                !plan.final_failed,
                "the replacement final snapshot's report must match the outcome"
            );
            prop_assert_eq!(
                snapshot.requested_locale().clone(),
                langid!("de-DE"),
                "the replacement resolver must supply the final request"
            );
            Ok(Some(snapshot.build_failed()))
        }
        Disposition::Terminate(reason) => {
            handle.complete_terminal(reason);
            Ok(None)
        }
        Disposition::Abandon => {
            drop(handle);
            Ok(None)
        }
    }
}

/// A direct abandonment with a live handle still emits one warning, so the
/// silent-branch assertion is not vacuous.
#[test]
fn abandonment_positive_control_is_not_silent() {
    let resolver = RecordingResolverHandle::new(langid!("en-GB"), langid!("fr-FR"));
    let factory = ScriptedFactory::new();
    factory.succeed("boot", langid!("fr"));
    let ((), captured) = super::capture::capture_during(|| {
        let handle = BootLocalizer::new(resolver.shared(), factory.factory()).build();
        drop(handle);
    });
    assert_eq!(
        event_pairs(&captured),
        vec![abandoned_event()],
        "dropping a live boot handle must emit the fixed warning"
    );
}
