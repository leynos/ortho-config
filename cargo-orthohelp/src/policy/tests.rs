//! Tests for the `cargo-orthohelp` policy report contract.

use super::*;
use insta::assert_snapshot;
use rstest::rstest;
use serde_json::{Value, json};

#[rstest]
fn empty_report_uses_tool_owned_schema_version() {
    let report = PolicyReport::empty(PolicyMode::Warn);

    assert_eq!(report.version, ORTHO_POLICY_REPORT_SCHEMA_VERSION);
    assert_eq!(report.tool, "cargo-orthohelp");
    assert_eq!(report.mode, PolicyMode::Warn);
    assert_eq!(report.results, [] as [PolicyResult; 0]);
    assert_eq!(report.summary, PolicySummary::default());
}

#[test]
fn policy_mode_defaults_to_off() {
    // The documented enforcement default is `off`; a `Default` that drifted to
    // `deny` would silently make every caller enforcing a policy.
    assert_eq!(PolicyMode::default(), PolicyMode::Off);
}

#[rstest]
fn report_serializes_stable_machine_fields() {
    let report = sample_policy_report();

    let value = serde_json::to_value(report).expect("serialize policy report");
    let version = field(&value, "version").expect("version field");
    assert_eq!(version, "1");
    let tool = field(&value, "tool").expect("tool field");
    assert_eq!(tool, "cargo-orthohelp");
    let mode = field(&value, "mode").expect("mode field");
    assert_eq!(mode, "warn");
    let results = field(&value, "results").expect("results field");
    let serialized_result = first_array_item(results).expect("results should be non-empty");
    let rule_id = field(serialized_result, "rule_id").expect("rule_id field");
    assert_eq!(rule_id, "agent-native.vocabulary.canonical-flag");
    let code = field(serialized_result, "code").expect("code field");
    assert_eq!(code, "canonical_flag_missing");
    let severity = field(serialized_result, "severity").expect("severity field");
    assert_eq!(severity, "warn");
    let summary = field(&value, "summary").expect("summary field");
    let warn = field(summary, "warn").expect("warn field");
    assert_eq!(warn, 1);
    let total = field(summary, "total").expect("total field");
    assert_eq!(total, 1);
}

#[rstest]
fn policy_report_json_snapshot_covers_wire_contract() {
    let json = serde_json::to_string_pretty(&sample_policy_report())
        .expect("serialize policy report snapshot");

    assert_snapshot!(json, @r###"
    {
      "version": "1",
      "tool": "cargo-orthohelp",
      "mode": "warn",
      "results": [
        {
          "rule_id": "agent-native.vocabulary.canonical-flag",
          "code": "canonical_flag_missing",
          "severity": "warn",
          "message": "Use --json for structured output.",
          "location": {
            "file": "Cargo.toml",
            "range": {
              "start": {
                "line": 12,
                "column": 1
              },
              "end": {
                "line": 12,
                "column": 20
              }
            }
          }
        }
      ],
      "summary": {
        "off": 0,
        "warn": 1,
        "deny": 0,
        "total": 1
      },
      "exceptions": [],
      "vocabulary": {
        "verbs": [],
        "flags": []
      }
    }
    "###);
}

#[rstest]
#[case(PolicySeverity::Off, (1, 0, 0, 1))]
#[case(PolicySeverity::Warn, (0, 1, 0, 1))]
#[case(PolicySeverity::Deny, (0, 0, 1, 1))]
fn summary_counts_severity_without_parsing_messages(
    #[case] severity: PolicySeverity,
    #[case] expected: (usize, usize, usize, usize),
) {
    let result = PolicyResult::new(
        "agent-native.example",
        "example",
        severity,
        "message text is not a contract",
    );

    let summary = PolicySummary::from_results(&[result]);
    assert_eq!(
        (summary.off, summary.warn, summary.deny, summary.total),
        expected
    );
}

#[rstest]
#[case(json!({"tool": "cargo-orthohelp", "mode": "warn", "results": []}))]
#[case(json!({"version": "1", "mode": "warn", "results": []}))]
#[case(json!({"version": "1", "tool": "cargo-orthohelp", "results": []}))]
#[case(json!({"version": "1", "tool": "cargo-orthohelp", "mode": "warn"}))]
#[case(json!({"version": "1", "tool": "cargo-orthohelp", "mode": "warn", "results": []}))]
fn missing_required_report_fields_fail_deserialization(#[case] payload: Value) {
    let error = serde_json::from_value::<PolicyReport>(payload)
        .expect_err("missing required report fields should fail");

    assert!(
        error.is_data() || error.is_syntax(),
        "expected a data or syntax error, got {error}"
    );
}

#[rstest]
fn a_absent_replacement_is_not_serialized() {
    let result = PolicyResult::new("rule", "code", PolicySeverity::Warn, "message");
    let value = serde_json::to_value(&result).expect("serialize a result without a replacement");

    assert!(
        field(&value, "replacement").is_err(),
        "a `None` replacement must not appear on the wire"
    );
}

#[rstest]
fn a_present_replacement_serializes_verbatim() {
    let result = PolicyResult::new("rule", "code", PolicySeverity::Warn, "message")
        .with_replacement("--json");
    let value = serde_json::to_value(&result).expect("serialize a result with a replacement");

    assert_eq!(
        field(&value, "replacement").ok().and_then(Value::as_str),
        Some("--json"),
        "the replacement must serialize verbatim"
    );
}

#[rstest]
fn a_report_written_before_the_replacement_field_deserializes() {
    // Schema version 1 is unchanged: `replacement` is additive and defaulted,
    // so a report captured from an earlier release still loads.
    let legacy = json!({
        "version": "1",
        "tool": "cargo-orthohelp",
        "mode": "warn",
        "results": [{
            "rule_id": "agent-native.example",
            "code": "example",
            "severity": "warn",
            "message": "legacy finding"
        }],
        "summary": { "off": 0, "warn": 1, "deny": 0, "total": 1 }
    });

    let report: PolicyReport =
        serde_json::from_value(legacy).expect("a version-1 report without the field must load");
    let replacement = report
        .results
        .first()
        .map(|finding| finding.replacement.as_deref());

    assert_eq!(
        replacement,
        Some(None),
        "a legacy finding must deserialize with no replacement"
    );
}

/// An absent replacement stays off the wire rather than becoming `null`.
///
/// Consumers read `replacement` as advice; a serialized `null` would make an
/// absent recommendation look like a present one that failed to render.
#[rstest]
fn absent_replacement_is_omitted_from_the_wire() {
    let finding = PolicyResult::new("r", "c", PolicySeverity::Warn, "m");
    let value = serde_json::to_value(&finding).expect("serialize finding");

    assert!(
        value.get("replacement").is_none(),
        "absent replacement must not appear on the wire, got {value}"
    );
}

/// A present replacement serializes as the canonical usage string.
#[rstest]
fn present_replacement_serializes_as_canonical_usage() {
    let finding = PolicyResult::new("r", "c", PolicySeverity::Warn, "m")
        .with_replacement("--emoji auto|always|never");
    let value = serde_json::to_value(&finding).expect("serialize finding");

    assert_eq!(
        value.get("replacement").and_then(Value::as_str),
        Some("--emoji auto|always|never"),
        "the replacement must round-trip unchanged"
    );
}

/// A version-1 report written before the field existed still deserializes.
///
/// The policy-report schema version stays `"1"`, so an older writer's report
/// is a supported input and must not fail on the added key.
#[rstest]
fn version_one_report_without_replacement_deserializes() {
    let payload = json!({
        "version": "1",
        "tool": "cargo-orthohelp",
        "mode": "warn",
        "results": [{
            "rule_id": "agent-native.example",
            "code": "example",
            "severity": "warn",
            "message": "message text is not a contract",
            "location": null
        }],
        "summary": { "off": 0, "warn": 1, "deny": 0, "total": 1 }
    });

    let report: PolicyReport =
        serde_json::from_value(payload).expect("a version-1 report predates the field");
    let finding = report
        .results
        .first()
        .expect("the payload declares one finding");

    assert_eq!(
        finding.replacement, None,
        "an older report carries no replacement"
    );
}

fn field<'a>(value: &'a Value, name: &str) -> Result<&'a Value, String> {
    value
        .get(name)
        .ok_or_else(|| format!("JSON object should contain `{name}`"))
}

fn first_array_item(value: &Value) -> Result<&Value, String> {
    value
        .as_array()
        .and_then(|items| items.first())
        .ok_or_else(|| "JSON value should be a non-empty array".to_owned())
}

fn sample_policy_report() -> PolicyReport {
    let location = SourceLocation {
        file: "Cargo.toml".to_owned(),
        range: Some(SourceRange {
            start: SourcePosition {
                line: 12,
                column: 1,
            },
            end: SourcePosition {
                line: 12,
                column: 20,
            },
        }),
    };
    let result = PolicyResult::new(
        "agent-native.vocabulary.canonical-flag",
        "canonical_flag_missing",
        PolicySeverity::Warn,
        "Use --json for structured output.",
    )
    .with_location(location);

    PolicyReport::with_results(PolicyMode::Warn, vec![result])
}
// weave: run 'weave explain cargo-orthohelp/src/policy/tests.rs' for per-hunk detail, 'weave check' to verify your resolution
