//! Fixed-seed reachability sample for the global-option properties.
//!
//! The sampled properties would pass vacuously if the generator never produced
//! a nested finding, never produced a boolean-policy finding, or never let an
//! exception actually suppress one. This module draws a fixed number of
//! contexts and related exceptions from a fixed seed and asserts each reachable
//! finding-code, place, and outcome combination occurs.

use std::collections::BTreeSet;

use proptest::strategy::Strategy;

use ortho_config::AgentContext;
use ortho_config::agent_context::PolicyException;

use super::global_options::check_global_options;
use super::global_options_generators::{
    any_context, any_context_and_exception, command_of, spelling_of,
};
use crate::policy::{PolicyInputs, PolicyMode, PolicyReport, PolicyResult};

/// Every finding code the rule can emit.
const CODES: [&str; 2] = ["global_option_near_miss", "global_option_value"];

/// A fixed-seed sample reaches every verdict, place, and suppression outcome.
///
/// The sampled properties would pass vacuously if the generator never produced
/// a nested finding, never produced a boolean-policy finding, or never let an
/// exception actually suppress one. This test draws a fixed number of contexts
/// and related exceptions from a fixed seed and asserts each reachable
/// combination occurs, so the reachability is measured rather than assumed.
#[test]
fn a_fixed_seed_sample_reaches_every_combination() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

    let mut runner = TestRunner::new_with_rng(
        Config {
            cases: 4096,
            ..Config::default()
        },
        TestRng::from_seed(RngAlgorithm::ChaCha, &[7_u8; 32]),
    );
    let mut reached = ReachedCombinations::default();
    for _ in 0..4096 {
        let context = any_context()
            .new_tree(&mut runner)
            .expect("the context strategy always produces a value")
            .current();
        reached.record_verdicts(&context);

        let (related_context, exception) = any_context_and_exception()
            .new_tree(&mut runner)
            .expect("the related-exception strategy always produces a value")
            .current();
        reached.record_suppression(&related_context, &exception);
    }
    reached.assert_all_reached();
}

/// The finding-code, place, and suppression-outcome combinations observed.
#[derive(Debug, Default)]
struct ReachedCombinations {
    /// Every recorded combination, as `code place outcome`.
    combinations: BTreeSet<String>,
    /// Outcomes that contradict the rule, which must never occur.
    unexpected: BTreeSet<String>,
}

impl ReachedCombinations {
    /// Records every finding initially reported and its place.
    fn record_verdicts(&mut self, context: &AgentContext) {
        for finding in
            &check_global_options(context, PolicyMode::Deny, &PolicyInputs::default()).results
        {
            let place = place_of(context, &finding.message);
            self.combinations
                .insert(format!("{} {place} reported", finding.code));
        }
    }

    /// Records what one generated exception does to each finding.
    ///
    /// The outcome is decided per finding, by the finding's own code, place,
    /// and path. A context that reports a finding on two commands therefore
    /// distinguishes the one the exception covers from the one it leaves,
    /// which a context-wide count cannot do.
    fn record_suppression(&mut self, context: &AgentContext, exception: &PolicyException) {
        let plain = check_global_options(context, PolicyMode::Deny, &PolicyInputs::default());
        if plain.results.is_empty() {
            return;
        }
        let mut with = context.clone();
        with.policy.exceptions.push(exception.clone());
        let after = check_global_options(&with, PolicyMode::Deny, &PolicyInputs::default());

        for finding in &plain.results {
            let Some(outcome) = outcome_for(finding, exception, &plain, &after) else {
                continue;
            };
            let place = place_of(context, &finding.message);
            let key = format!("{} {place} {outcome}", finding.code);
            if outcome.starts_with("unexpected") {
                self.unexpected.insert(key);
            } else {
                self.combinations.insert(key);
            }
        }
    }

    /// Panics naming the first combination the sample never reached.
    fn assert_all_reached(&self) {
        for code in CODES {
            for place in ["root", "nested"] {
                self.assert_place(code, place);
                assert_outcome(&self.combinations, code, place, "wrong-kind");
                assert_outcome(&self.combinations, code, place, "decoy");
            }
        }
        assert!(
            self.unexpected.is_empty(),
            "the rule suppressed or kept a finding against its own scope: {:?}",
            self.unexpected
        );
    }

    /// Panics if one finding code and place pair was not reported and covered.
    fn assert_place(&self, code: &str, place: &str) {
        let reported = format!("{code} {place} reported");
        assert!(
            self.combinations.contains(&reported),
            "the fixed-seed sample never reported {code} at {place}; reached: {:?}",
            self.combinations
        );
        for outcome in ["suppressed", "other-scope"] {
            let expected = format!("{code} {place} {outcome}");
            assert!(
                self.combinations.contains(&expected),
                "the fixed-seed sample never reached {expected}; reached: {:?}",
                self.combinations
            );
        }
    }
}

/// Classifies one finding's fate under the added exception.
///
/// A combination is returned only when exactly one mismatch explains the
/// outcome: a wrong kind is recorded only where the scope covers, an
/// other-scope outcome only where the name and kind match, and a decoy only
/// where the kind and scope match. Over-determined combinations are skipped,
/// so each recorded reason is the one that decided the result.
fn outcome_for(
    finding: &PolicyResult,
    exception: &PolicyException,
    plain: &PolicyReport,
    after: &PolicyReport,
) -> Option<&'static str> {
    let names = exception.name.trim_start_matches('-') == spelling_of(&finding.message);
    let own_path = command_of(&finding.message);
    let scope_covers = exception
        .command_path
        .as_deref()
        .is_none_or(|path| path == own_path);
    let is_flag = exception.kind == "flag";
    let before = occurrences(plain, finding);
    let remaining = occurrences(after, finding);
    match (names, is_flag, scope_covers) {
        (true, true, true) if remaining == 0 => Some("suppressed"),
        (true, true, true) => Some("unexpected-kept"),
        (true, true, false) if remaining == before => Some("other-scope"),
        (true, false, true) if remaining == before => Some("wrong-kind"),
        (false, true, true) if remaining == before => Some("decoy"),
        (true, true, false) | (true, false, true) | (false, true, true) => {
            Some("unexpected-suppressed")
        }
        _ => None,
    }
}

/// Returns how many findings equal the supplied one.
fn occurrences(report: &PolicyReport, finding: &PolicyResult) -> usize {
    report
        .results
        .iter()
        .filter(|other| other.code == finding.code && other.message == finding.message)
        .count()
}

/// Returns the place a finding names: `root`, or `nested` otherwise.
///
/// The command is found by matching the rendered path against the context, and
/// the place is its segment count, which is the rule's own definition. An empty
/// path is therefore nested, not root.
fn place_of(context: &AgentContext, message: &str) -> &'static str {
    let rendered = command_of(message);
    match context
        .commands
        .iter()
        .find(|command| command.path.join(" ") == rendered)
    {
        Some(command) if command.path.len() == 1 => "root",
        _ => "nested",
    }
}

/// Panics if one code, place, and outcome combination was not reached.
fn assert_outcome(combinations: &BTreeSet<String>, code: &str, place: &str, outcome: &str) {
    let expected = format!("{code} {place} {outcome}");
    assert!(
        combinations.contains(&expected),
        "the fixed-seed sample never reached {expected}; reached: {combinations:?}"
    );
}
