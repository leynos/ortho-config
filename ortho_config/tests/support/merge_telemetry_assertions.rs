//! Bounded-vocabulary assertions shared by the merge telemetry suites.
//!
//! Split from `merge_telemetry.rs` so each suite stays within the repository's
//! 400-line code file ceiling, and so the redaction check has one definition:
//! two copies would drift in which fields count as allowed.

use super::capture_support::Captured;

/// Field names a bounded merge event may carry.
const ALLOWED_FIELDS: &[&str] = &[
    "event",
    "message",
    "operation",
    "source",
    "outcome",
    "category",
];

/// Input values that must never appear in an emitted field.
const SENSITIVE_INPUTS: &[&str] = &[
    "MERGE_TELEMETRY_JOBS",
    "MERGE_CMDS_TELEMETRY_JOBS",
    "UNRELATED_SECRET_KEY",
    super::PROCESS_INPUT_SENTINEL,
    super::PARSER_KEY_SENTINEL,
    super::PARSER_VALUE_SENTINEL,
    super::COLLISION_PARENT_SENTINEL,
    super::COLLISION_CHILD_SENTINEL,
    super::NESTING_INPUT_KEY,
    super::NESTING_INPUT_VALUE,
    "secret-injected-value",
    "/secret/injected/path",
];

fn merge_events(events: &[Captured]) -> impl Iterator<Item = &Captured> {
    events
        .iter()
        .filter(|event| event.field("event") == "merge.layer")
}

/// Find the single merge event matching an operation, source, and outcome.
///
/// # Panics
///
/// Panics when the capture does not hold exactly one such event, so a case
/// that silently recorded nothing fails rather than asserting against an
/// absent event.
pub fn find_event<'events>(
    events: &'events [Captured],
    operation: &str,
    source: &str,
    outcome: &str,
) -> &'events Captured {
    let matching_events = merge_events(events)
        .filter(|event| {
            event.field("operation") == operation
                && event.field("source") == source
                && event.field("outcome") == outcome
        })
        .collect::<Vec<_>>();
    match matching_events.as_slice() {
        [event] => event,
        _ => panic!("captured events must contain exactly one bounded merge event"),
    }
}

/// Assert the complete `csv_env` lifecycle recorded for one `data()` call.
///
/// A normal return must emit exactly two events and nothing else: the attempt,
/// then the terminal outcome. Filtering by operation first would let a
/// malformed extra event escape, so the whole captured set is checked, and both
/// events must carry `operation = csv_env`.
///
/// # Panics
///
/// Panics when the capture does not hold exactly two `merge.layer` events, both
/// labelled `csv_env`, with one `attempt` followed by one terminal event with
/// the expected source, outcome, and category, or when either event carries a
/// field outside the bounded vocabulary.
pub fn assert_csv_env_lifecycle<'events>(
    events: &'events [Captured],
    source: &str,
    outcome: &str,
    category: &str,
) -> &'events Captured {
    let [attempt, terminal] = events else {
        panic!("expected exactly two captured events, got {}", events.len());
    };

    for event in [attempt, terminal] {
        assert_eq!(
            event.field("event"),
            "merge.layer",
            "every captured event must be a merge.layer event"
        );
        assert_eq!(
            event.field("operation"),
            "csv_env",
            "every captured event must be labelled csv_env"
        );
        for (name, _) in event.fields() {
            assert!(
                ALLOWED_FIELDS.contains(&name),
                "unexpected csv_env event field `{name}`"
            );
        }
    }

    assert_eq!(
        attempt.field("source"),
        source,
        "the attempt must record the source that data() selected"
    );
    assert_eq!(
        attempt.field("outcome"),
        "attempt",
        "the first csv_env event must be the attempt"
    );
    assert_eq!(
        attempt.field("category"),
        "none",
        "an attempt never carries an error category"
    );

    assert_eq!(
        terminal.field("source"),
        source,
        "the terminal event must record the same source as the attempt"
    );
    assert_eq!(
        terminal.field("outcome"),
        outcome,
        "unexpected terminal outcome for the csv_env boundary"
    );
    assert_eq!(
        terminal.field("category"),
        category,
        "unexpected terminal category for the csv_env boundary"
    );

    terminal
}

/// Assert every merge event uses only allowed fields and leaks no input.
///
/// # Panics
///
/// Panics when the capture holds no merge event at all, or when an event
/// carries an unexpected field name or echoes a sensitive input value.
pub fn assert_bounded_and_redacted(events: &[Captured]) {
    let merge_events = merge_events(events).collect::<Vec<_>>();
    assert!(
        !merge_events.is_empty(),
        "redaction checks require captured merge events"
    );

    for event in merge_events {
        for (name, value) in event.fields() {
            assert!(
                ALLOWED_FIELDS.contains(&name),
                "unexpected merge event field `{name}`"
            );
            for sensitive in SENSITIVE_INPUTS {
                assert!(
                    !value.contains(sensitive),
                    "field `{name}` leaked `{sensitive}`: {value}"
                );
            }
        }
    }
}
