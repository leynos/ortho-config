//! Exhaustive finite decision matrix for per-rule severity levels.

use googletest::prelude::*;
use pretty_assertions::assert_eq;
use rstest::rstest;

use super::rule_levels_witnesses::{Witness, witness_for};
use crate::policy::config::rule_levels::RULE_IDS;
use crate::policy::{
    PolicyInputs, PolicyMode, PolicyReport, PolicyResult, PolicySeverity, RuleLevels,
};

/// One configured level setting.
#[derive(Debug, Clone, Copy)]
pub(super) enum Setting {
    /// The identifier is absent from the rules table.
    Absent,
    /// Configured to `off`.
    Off,
    /// Configured to `warn`.
    Warn,
    /// Configured to `deny`.
    Deny,
}

impl Setting {
    /// All four settings in matrix order.
    const ALL: [Self; 4] = [Self::Absent, Self::Off, Self::Warn, Self::Deny];

    /// Builds the inputs for this setting on one identifier.
    fn inputs(self, rule_id: &str) -> PolicyInputs {
        let Some(severity) = self.configured() else {
            return PolicyInputs::default();
        };
        let levels = RuleLevels::try_new([(rule_id, severity)])
            .expect("inventory witness identifier should build levels");
        PolicyInputs::with_rule_levels(levels)
    }

    /// The configured level this setting carries, if any.
    const fn configured(self) -> Option<PolicySeverity> {
        match self {
            Self::Absent => None,
            Self::Off => Some(PolicySeverity::Off),
            Self::Warn => Some(PolicySeverity::Warn),
            Self::Deny => Some(PolicySeverity::Deny),
        }
    }
}

/// Builds the expected report independently from witnessed default rows.
pub(super) fn expected_after_levels(
    default_report: &PolicyReport,
    rule_id: &str,
    mode: PolicyMode,
    setting: Setting,
) -> PolicyReport {
    let rows = if mode == PolicyMode::Off {
        Vec::new()
    } else {
        default_report
            .results
            .iter()
            .filter_map(|row| match setting.configured() {
                Some(PolicySeverity::Off) if row.rule_id == rule_id => None,
                Some(level) if row.rule_id == rule_id => {
                    let mut adjusted = row.clone();
                    adjusted.severity = level;
                    Some(adjusted)
                }
                None | Some(_) => Some(row.clone()),
            })
            .collect::<Vec<PolicyResult>>()
    };
    PolicyReport {
        summary: crate::policy::PolicySummary::from_results(&rows),
        results: rows,
        ..default_report.clone()
    }
}

/// Every witnessed rule trips its witness before any level is configured.
#[rstest]
#[case::malformed(RULE_IDS[0])]
#[case::redundant(RULE_IDS[1])]
#[case::duplicate(RULE_IDS[2])]
#[case::destructive(RULE_IDS[3])]
#[case::prompt(RULE_IDS[4])]
#[case::bypass_unknown(RULE_IDS[5])]
#[case::undeclared(RULE_IDS[6])]
#[case::json_missing(RULE_IDS[7])]
#[case::noncanonical_verb(RULE_IDS[8])]
#[case::noncanonical_flag(RULE_IDS[9])]
#[case::near_miss(RULE_IDS[10])]
#[case::value(RULE_IDS[11])]
fn every_rule_has_a_positive_witness(#[case] rule_id: &str) {
    let witness: Witness = witness_for(rule_id);
    let report = witness.evaluate(PolicyMode::Warn, &PolicyInputs::default());
    assert!(
        report.results.iter().any(|row| row.rule_id == rule_id),
        "witness should emit {rule_id}, got {:#?}",
        report.results
    );
}

/// Full 12 x 3 x 4 decision matrix.
#[test]
fn every_rule_and_setting_matches_the_expected_report() {
    let mut decisions = 0_usize;
    for rule_id in RULE_IDS {
        for mode in [PolicyMode::Off, PolicyMode::Warn, PolicyMode::Deny] {
            for setting in Setting::ALL {
                let witness = witness_for(rule_id);
                let default_report = witness.evaluate(mode, &PolicyInputs::default());
                let inputs = setting.inputs(rule_id);
                let actual = witness.evaluate(mode, &inputs);
                let expected = expected_after_levels(&default_report, rule_id, mode, setting);
                assert_that!(
                    actual.results,
                    eq(&expected.results),
                    "rule {rule_id}, mode {mode}, setting {setting:?}"
                );
                assert_eq!(
                    actual.summary, expected.summary,
                    "summary for {rule_id} in {mode} with {setting:?}"
                );
                assert_eq!(actual.mode, mode, "report mode stays global for {rule_id}");
                assert_eq!(
                    actual.vocabulary, default_report.vocabulary,
                    "vocabulary stays unchanged for {rule_id}"
                );
                decisions += 1;
            }
        }
    }
    assert_eq!(decisions, 144, "the matrix must make 144 decisions");
}
