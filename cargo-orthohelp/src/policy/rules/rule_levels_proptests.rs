//! Sampled property tests for per-rule severity levels.

use proptest::prelude::*;

use super::rule_levels_witnesses::witness_for;
use crate::policy::config::rule_levels::{
    CONFIG_DUPLICATE_EXCEPTION, CONFIG_REDUNDANT_EXCEPTION, RULE_IDS,
};
use crate::policy::{
    ExceptionKind, PolicyConfig, PolicyException, PolicyInputs, PolicyMode, PolicyReport,
    PolicySeverity, PolicySummary, RuleLevels, evaluate::evaluate,
};

/// One generated rule-level entry, retaining insertion order for duplicate keys.
#[derive(Debug, Clone)]
struct Entry {
    /// Stable rule identifier selected for this entry.
    rule_id: &'static str,
    /// Configured severity for that identifier.
    severity: PolicySeverity,
}

/// Strategy generating any valid severity level.
fn severity_strategy() -> impl Strategy<Value = PolicySeverity> {
    prop_oneof![
        Just(PolicySeverity::Off),
        Just(PolicySeverity::Warn),
        Just(PolicySeverity::Deny)
    ]
}

/// Strategy generating an ordered sequence of valid rule-level entries.
fn entries_strategy() -> impl Strategy<Value = Vec<Entry>> {
    prop::collection::vec(
        (prop::sample::select(RULE_IDS.to_vec()), severity_strategy())
            .prop_map(|(rule_id, severity)| Entry { rule_id, severity }),
        0..=RULE_IDS.len(),
    )
}

/// Strategy generating each effective policy mode.
fn mode_strategy() -> impl Strategy<Value = PolicyMode> {
    prop_oneof![
        Just(PolicyMode::Off),
        Just(PolicyMode::Warn),
        Just(PolicyMode::Deny)
    ]
}

/// Builds checked rule levels from generated entries, keeping the last duplicate.
fn levels_from_entries(entries: &[Entry]) -> RuleLevels {
    RuleLevels::try_new(entries.iter().map(|entry| (entry.rule_id, entry.severity)))
        .expect("generated identifiers are in the inventory")
}

/// Test-only oracle that applies generated entries to witnessed default rows.
fn expected_with_entries(
    default_report: &PolicyReport,
    mode: PolicyMode,
    entries: &[Entry],
) -> PolicyReport {
    let mut expected = default_report.clone();
    if mode == PolicyMode::Off {
        expected.results.clear();
        expected.summary = PolicySummary::default();
        return expected;
    }
    let rows: Vec<_> = expected
        .results
        .iter()
        .filter_map(|row| {
            match entries
                .iter()
                .rev()
                .find(|entry| entry.rule_id == row.rule_id)
                .map(|entry| entry.severity)
            {
                None => Some(row.clone()),
                Some(PolicySeverity::Off) => None,
                Some(severity) => {
                    let mut adjusted = row.clone();
                    adjusted.severity = severity;
                    Some(adjusted)
                }
            }
        })
        .collect();
    expected.summary = PolicySummary::from_results(&rows);
    expected.results = rows;
    expected
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn generated_maps_match_the_oracle_across_witnesses(
        entries in entries_strategy(),
        mode in mode_strategy(),
    ) {
        let inputs = PolicyInputs::with_rule_levels(levels_from_entries(&entries));
        for rule_id in RULE_IDS {
            let witness = witness_for(rule_id);
            let default_report = witness.evaluate(mode, &PolicyInputs::default());
            let actual = witness.evaluate(mode, &inputs);
            let expected = expected_with_entries(&default_report, mode, &entries);
            prop_assert_eq!(&actual.results, &expected.results, "rule {} mode {}", rule_id, mode);
            prop_assert_eq!(&actual.summary, &expected.summary);
        }
    }

    #[test]
    fn shuffled_insertion_order_is_equivalent(
        entries in entries_strategy(),
        mode in mode_strategy(),
    ) {
        let mut unique: Vec<Entry> = Vec::new();
        for entry in &entries {
            unique.retain(|kept| kept.rule_id != entry.rule_id);
            unique.push(entry.clone());
        }
        let forward = levels_from_entries(&unique);
        let mut reversed_entries = unique.clone();
        reversed_entries.reverse();
        let reversed = levels_from_entries(&reversed_entries);
        prop_assert_eq!(&forward, &reversed);
        for rule_id in RULE_IDS {
            let witness = witness_for(rule_id);
            prop_assert_eq!(
                witness.evaluate(mode, &PolicyInputs::with_rule_levels(forward.clone())).results,
                witness.evaluate(mode, &PolicyInputs::with_rule_levels(reversed.clone())).results
            );
        }
    }

    #[test]
    fn conflicting_siblings_apply_independently(
        redundant in severity_strategy(),
        duplicate in severity_strategy(),
        repeat_count in 2..=5usize,
    ) {
        let config = PolicyConfig {
            mode: PolicyMode::Warn,
            exceptions: (0..repeat_count)
                .map(|index| PolicyException {
                    kind: ExceptionKind::Verb,
                    name: "get".to_owned(),
                    reason: format!("repeat {index}"),
                    command_path: None,
                })
                .collect(),
        };
        let entries = vec![
            Entry { rule_id: CONFIG_REDUNDANT_EXCEPTION, severity: redundant },
            Entry { rule_id: CONFIG_DUPLICATE_EXCEPTION, severity: duplicate },
        ];
        let inputs = PolicyInputs::with_rule_levels(levels_from_entries(&entries));
        let default_report = evaluate(&config, &PolicyInputs::default());
        let actual = evaluate(&config, &inputs);
        let expected = expected_with_entries(&default_report, PolicyMode::Warn, &entries);
        prop_assert_eq!(actual.results, expected.results);
        prop_assert_eq!(actual.summary, expected.summary);
    }

    #[test]
    fn evaluation_does_not_mutate_inputs(
        entries in entries_strategy(),
        mode in mode_strategy(),
    ) {
        let inputs = PolicyInputs::with_rule_levels(levels_from_entries(&entries));
        let snapshot = inputs.clone();
        for rule_id in RULE_IDS {
            let checked = witness_for(rule_id).evaluate(mode, &inputs);
            prop_assert_eq!(checked.mode, mode, "report mode stays global");
        }
        prop_assert_eq!(&inputs, &snapshot);
    }
}

/// Negative controls rejecting oracles that deduplicate, borrow a sibling
/// level or count before filtering.
#[test]
fn negative_controls_reject_degraded_oracles() {
    let config = PolicyConfig {
        mode: PolicyMode::Warn,
        exceptions: vec![
            PolicyException {
                kind: ExceptionKind::Verb,
                name: "get".to_owned(),
                reason: "first".to_owned(),
                command_path: None,
            },
            PolicyException {
                kind: ExceptionKind::Verb,
                name: "get".to_owned(),
                reason: "second".to_owned(),
                command_path: None,
            },
        ],
    };
    let entries = vec![Entry {
        rule_id: CONFIG_REDUNDANT_EXCEPTION,
        severity: PolicySeverity::Deny,
    }];
    let inputs = PolicyInputs::with_rule_levels(levels_from_entries(&entries));
    let actual = evaluate(&config, &inputs);
    let default_report = evaluate(&config, &PolicyInputs::default());
    let mut dropped = actual.results.clone();
    dropped.dedup_by(|left, right| left.rule_id == right.rule_id);
    assert_ne!(
        actual.results, dropped,
        "dropping repeated identifiers must fail"
    );
    let sibling = evaluate(
        &config,
        &PolicyInputs::with_rule_levels(
            RuleLevels::try_new([(CONFIG_DUPLICATE_EXCEPTION, PolicySeverity::Deny)])
                .expect("inventory"),
        ),
    );
    assert_ne!(
        actual.results, sibling.results,
        "using sibling level must fail"
    );
    assert_ne!(
        actual.summary,
        PolicySummary::from_results(&default_report.results),
        "counting before filtering must fail"
    );
}
