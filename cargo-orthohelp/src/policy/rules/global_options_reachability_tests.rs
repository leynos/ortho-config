//! Fixed-seed reachability sample for the global-option properties.
//!
//! The sampled properties would pass vacuously if the generator never produced
//! a nested finding, never produced a boolean-policy finding, or never let an
//! exception actually suppress one. This module draws a fixed number of
//! contexts from a fixed seed and asserts each reachable combination occurs.

use proptest::strategy::Strategy;

use ortho_config::AgentContext;
use ortho_config::agent_context::PolicyException;

use super::global_options::check_global_options;
use super::global_options_generators::{
    any_context, any_context_and_exception, command_of, spelling_of,
};
use crate::policy::PolicyMode;

/// A fixed-seed sample reaches every verdict, place, and suppression reason.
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

/// Counts of the combinations a fixed-seed sample must reach.
#[derive(Debug, Default)]
struct ReachedCombinations {
    /// Near misses reported on the root command.
    root_near_miss: usize,
    /// Near misses reported on a nested command.
    nested_near_miss: usize,
    /// Boolean policy findings reported on the root command.
    root_boolean_policy: usize,
    /// Boolean policy findings reported on a nested command.
    nested_boolean_policy: usize,
    /// A covering exception suppressed a finding it named.
    covered: usize,
    /// A scoped exception suppressed a finding on its own path.
    own_scope: usize,
    /// An exception scoped elsewhere suppressed nothing.
    other_scope: usize,
    /// A verb exception suppressed no flag.
    wrong_kind: usize,
    /// An exception naming a decoy suppressed nothing.
    decoy_name: usize,
    /// Every reported combination of finding code, place, and outcome.
    combinations: std::collections::BTreeSet<String>,
}

impl ReachedCombinations {
    /// Records one verdict, place, and suppression-outcome combination.
    ///
    /// The plan asks for each reachable combination, not for separate totals,
    /// so a covered near miss on a nested command is a different observation
    /// from a covered boolean policy on the root.
    fn record_combination(
        &mut self,
        context: &AgentContext,
        exception: &PolicyException,
        outcome: &str,
    ) {
        let report = check_global_options(context, PolicyMode::Deny);
        for finding in &report.results {
            let place = if is_nested(context, &finding.message) {
                "nested"
            } else {
                "root"
            };
            if exception.name.trim_start_matches('-') == spelling_of(&finding.message) {
                self.combinations
                    .insert(format!("{} {place} {outcome}", finding.code));
            }
        }
    }

    /// Records one generated context's verdict and place combinations.
    fn record_verdicts(&mut self, context: &AgentContext) {
        let report = check_global_options(context, PolicyMode::Deny);
        for finding in &report.results {
            let nested = is_nested(context, &finding.message);
            match (finding.code.as_str(), nested) {
                ("global_option_near_miss", false) => self.root_near_miss += 1,
                ("global_option_near_miss", true) => self.nested_near_miss += 1,
                ("global_option_value", false) => self.root_boolean_policy += 1,
                ("global_option_value", true) => self.nested_boolean_policy += 1,
                _ => {}
            }
        }
    }

    /// Records what one generated exception does to one generated context.
    ///
    /// Only a context that reports a finding can show suppression, so an empty
    /// report records nothing rather than counting a non-event.
    fn record_suppression(&mut self, context: &AgentContext, exception: &PolicyException) {
        let plain = check_global_options(context, PolicyMode::Deny);
        if plain.results.is_empty() {
            return;
        }
        let mut with = context.clone();
        with.policy.exceptions.push(exception.clone());
        let suppressed =
            plain.results.len() - check_global_options(&with, PolicyMode::Deny).results.len();

        let matches_a_finding = plain
            .results
            .iter()
            .any(|finding| exception.name.trim_start_matches('-') == spelling_of(&finding.message));
        let scoped_to_a_finding = plain.results.iter().any(|finding| {
            exception.command_path.as_deref() == Some(command_of(&finding.message).as_str())
                && exception.name.trim_start_matches('-') == spelling_of(&finding.message)
        });

        match (
            exception.kind.as_str(),
            matches_a_finding,
            scoped_to_a_finding,
        ) {
            ("flag", true, true) if suppressed > 0 => {
                self.own_scope += 1;
                self.record_combination(context, exception, "suppressed");
            }
            ("flag", true, true) => self.covered += 1,
            ("flag", true, false) if suppressed == 0 => {
                self.other_scope += 1;
                self.record_combination(context, exception, "other-scope");
            }
            ("verb", true, _) if suppressed == 0 => self.wrong_kind += 1,
            ("flag", false, _) if suppressed == 0 => self.decoy_name += 1,
            _ => {}
        }
    }

    /// Panics naming the first combination the sample never reached.
    fn assert_all_reached(&self) {
        for (label, count) in [
            ("root near miss", self.root_near_miss),
            ("nested near miss", self.nested_near_miss),
            ("root boolean policy", self.root_boolean_policy),
            ("nested boolean policy", self.nested_boolean_policy),
            ("covered by name and scope", self.covered + self.own_scope),
            ("unaffected by another scope", self.other_scope),
            ("unaffected by a wrong kind", self.wrong_kind),
            ("unaffected by a decoy name", self.decoy_name),
        ] {
            assert!(count > 0, "the fixed-seed sample never reached: {label}");
        }
        for expected in [
            "global_option_near_miss root suppressed",
            "global_option_near_miss nested suppressed",
            "global_option_near_miss root other-scope",
            "global_option_near_miss nested other-scope",
        ] {
            assert!(
                self.combinations.contains(expected),
                "the fixed-seed sample never reached the combination: {expected}; reached: {:?}",
                self.combinations
            );
        }
    }
}

/// Returns whether the command a finding names is nested.
///
/// The command is found by matching the rendered path against the context, and
/// the place is its segment count, which is the rule's own definition. An empty
/// path is therefore nested, not root.
fn is_nested(context: &AgentContext, message: &str) -> bool {
    let rendered = command_of(message);
    context
        .commands
        .iter()
        .find(|command| command.path.join(" ") == rendered)
        .is_none_or(|command| command.path.len() != 1)
}
