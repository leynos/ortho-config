//! Sampled property tests for the global option rules.
//!
//! These are bounded regression checks over generated contexts, not proofs. The
//! oracle they compare with lives in [`super::global_options_oracle`] and
//! restates the rules from the specification; the mutant checkers in
//! [`super::global_options_controls`] show that each property rejects a checker
//! that breaks its own claim, so none of them passes vacuously.
//!
//! Each property is written against `fn(&AgentContext, PolicyMode) ->
//! PolicyReport` so a control can substitute a mutant for the real checker
//! without rewriting the property.

use proptest::collection::vec;
use proptest::option;
use proptest::prelude::*;

use super::global_options::check_global_options;
use super::global_options_exception_checks::check_exception_suppresses_exactly;
use super::global_options_generators::{any_context, any_context_and_exception, any_path};
use super::global_options_property_checks::{
    check_a_context_without_glossary_names_is_silent,
    check_adding_an_exception_never_adds_a_finding, check_appending_commands_only_adds_findings,
    check_checking_does_not_mutate_the_context, check_findings_match_the_oracle,
    check_findings_never_echo_declared_values, check_foreign_declared_values_do_not_matter,
    check_omission_never_adds_a_finding, check_reversing_distinct_paths_preserves_the_report,
    check_the_mode_argument_alone_decides_severity,
};
use crate::policy::PolicyReport;

/// Returns the findings as comparable `(code, message, replacement)` triples.
pub fn comparable(report: &PolicyReport) -> Vec<(String, String, Option<String>)> {
    report
        .results
        .iter()
        .map(|finding| {
            (
                finding.code.clone(),
                finding.message.clone(),
                finding.replacement.clone(),
            )
        })
        .collect()
}

/// Returns whether two reports hold the same findings in the same order.
pub(super) fn agree(actual: &PolicyReport, expected: &PolicyReport) -> bool {
    comparable(actual) == comparable(expected)
        && actual.summary == expected.summary
        && actual.vocabulary == expected.vocabulary
        && actual.mode == expected.mode
}

proptest! {
    /// `INV-exact`: the report equals the model's, finding for finding.
    #[test]
    fn findings_match_the_oracle(context in any_context()) {
        check_findings_match_the_oracle(check_global_options, &context)?;
    }

    /// `INV-mode`: `off` is silent, and the two enforcing modes share findings.
    #[test]
    fn the_mode_argument_alone_decides_severity(context in any_context()) {
        check_the_mode_argument_alone_decides_severity(check_global_options, &context)?;
    }

    /// `INV-omission`: deleting inputs or commands never adds a finding.
    #[test]
    fn omission_never_adds_a_finding(context in any_context(), keep in 0..4usize) {
        check_omission_never_adds_a_finding(check_global_options, &context, keep)?;
    }

    /// A context declaring no glossary name has no findings.
    #[test]
    fn a_context_without_glossary_names_is_silent(
        commands in vec((any_path(), 0..3usize), 0..3),
    ) {
        check_a_context_without_glossary_names_is_silent(check_global_options, commands)?;
    }

    /// `INV-exception`: adding an exception never adds a finding.
    ///
    /// The exception is generated from the context, so it names a spelling the
    /// context declares or a near miss the checker reports. An independent
    /// exception would rarely suppress anything, making the property vacuous.
    #[test]
    fn adding_an_exception_never_adds_a_finding(pair in any_context_and_exception()) {
        let (context, exception) = pair;
        check_adding_an_exception_never_adds_a_finding(check_global_options, &context, exception)?;
    }

    /// `INV-locality`: with a shared exception set, appending commands only adds.
    #[test]
    fn appending_commands_only_adds_findings(
        left in any_context(),
        right in any_context(),
    ) {
        check_appending_commands_only_adds_findings(check_global_options, left, right)?;
    }

    /// `INV-order`: permuting commands with distinct paths changes nothing.
    #[test]
    fn reversing_distinct_paths_preserves_the_report(context in any_context()) {
        check_reversing_distinct_paths_preserves_the_report(check_global_options, &context)?;
    }

    /// `INV-no-echo`: declared values never reach a finding's text.
    #[test]
    fn findings_never_echo_declared_values(
        context in any_context(),
        marker in "zz[A-Z][a-z]{5,8}",
    ) {
        check_findings_never_echo_declared_values(check_global_options, &context, &marker)?;
    }

    /// `INV-exception`, exactly: an exception suppresses what it names only.
    #[test]
    fn exceptions_suppress_exactly_what_they_name(context in any_context()) {
        check_exception_suppresses_exactly(check_global_options, &context)?;
    }

    /// The context is never modified by a check.
    #[test]
    fn checking_does_not_mutate_the_context(context in any_context()) {
        check_checking_does_not_mutate_the_context(check_global_options, &context)?;
    }

    /// Replacing a foreign declared value with another changes nothing.
    #[test]
    fn foreign_declared_values_do_not_matter(
        foreign in option::of("[a-z]{1,6}"),
        other in option::of("[a-z]{1,6}"),
    ) {
        check_foreign_declared_values_do_not_matter(check_global_options, foreign.as_ref(), other.as_ref())?;
    }
}
