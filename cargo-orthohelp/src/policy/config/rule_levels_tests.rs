//! Parser and TOML materialization tests for strict per-rule levels.

use rstest::rstest;
use serde_json::{Map, Value, json};

use super::{PolicyConfigMetadata, RuleLevelError, RuleLevels};
use crate::policy::levels::RULE_IDS;
use crate::policy::{PolicyMode, PolicySeverity};

const SECRET: &str = "sentinel-do-not-echo-7f3a";

fn parse_rules(rules: Value) -> Result<RuleLevels, serde_json::Error> {
    serde_json::from_value(rules)
}

fn parse_policy(policy: &Value) -> Result<Option<PolicyConfigMetadata>, serde_json::Error> {
    PolicyConfigMetadata::from_package_metadata(&json!({ "ortho_config": { "policy": policy } }))
}

fn rules_with(entries: &[(&str, Value)]) -> Value {
    Value::Object(
        entries
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect::<Map<_, _>>(),
    )
}

#[rstest]
fn absent_and_empty_rules_keep_every_default() {
    for policy in [
        json!({ "mode": "warn" }),
        json!({ "mode": "warn", "rules": {} }),
    ] {
        let parsed = parse_policy(&policy)
            .expect("parses")
            .expect("policy present");
        assert!(parsed.rules.is_empty(), "rules is empty");
        assert_eq!(parsed.rules.len(), 0, "no entries");
        assert_eq!(
            parsed.rules.level_for(RULE_IDS[0]),
            None,
            "no configured rule"
        );
    }
}

#[rstest]
#[case(PolicySeverity::Off)]
#[case(PolicySeverity::Warn)]
#[case(PolicySeverity::Deny)]
fn every_rule_identifier_accepts_each_level(#[case] expected: PolicySeverity) {
    let wire = serde_json::to_value(expected).expect("severity serialises to its wire name");
    for rule_id in RULE_IDS {
        let parsed =
            parse_rules(rules_with(&[(rule_id, wire.clone())])).expect("valid pair parses");
        assert_eq!(
            parsed.level_for(rule_id),
            Some(expected),
            "{rule_id} accepts {expected:?}"
        );
        assert_eq!(parsed.len(), 1, "one rule stored");
        assert_eq!(
            parsed.iter().collect::<Vec<_>>(),
            vec![(rule_id, expected)],
            "iteration returns pair"
        );
    }
}

#[rstest]
fn checked_construction_accepts_every_rule_and_keeps_last_duplicate() {
    let levels = RuleLevels::try_new(RULE_IDS.into_iter().enumerate().map(|(index, id)| {
        let severity = if index.is_multiple_of(2) {
            PolicySeverity::Warn
        } else {
            PolicySeverity::Deny
        };
        (id, severity)
    }))
    .expect("inventory identifiers valid");
    assert_eq!(levels.len(), RULE_IDS.len(), "every identifier stored");
    let duplicates = RuleLevels::try_new([
        (
            "agent-native.config.redundant-exception",
            PolicySeverity::Warn,
        ),
        (
            "agent-native.config.redundant-exception",
            PolicySeverity::Deny,
        ),
    ])
    .expect("canonical duplicate accepted");
    assert_eq!(
        duplicates.level_for("agent-native.config.redundant-exception"),
        Some(PolicySeverity::Deny),
        "last wins"
    );
}

#[rstest]
#[case("agent-native.config.unknown")]
#[case("agent-native.config.malformed_exception")]
#[case("agent-native.config.Malformed-Exception")]
#[case("agent-native.config.malformed-exception ")]
#[case(" agent-native.config.malformed-exception")]
#[case("malformed_exception")]
#[case("agent-native.config")]
fn unknown_rule_identifiers_are_rejected(#[case] rule_id: &str) {
    let error = parse_rules(rules_with(&[(rule_id, json!("deny"))])).expect_err("unknown id fails");
    assert!(error.is_data(), "unknown identifier is data error: {error}");
    assert!(
        error.to_string().contains("unknown rule identifier"),
        "names category: {error}"
    );
}

#[rstest]
#[case(json!("error"))]
#[case(json!("warning"))]
#[case(json!("Deny"))]
#[case(json!("DENY"))]
#[case(json!(" deny"))]
#[case(json!("deny "))]
#[case(json!(0))]
#[case(json!(true))]
#[case(json!(null))]
#[case(json!(["deny"]))]
#[case(json!({"level": "deny"}))]
fn invalid_rule_levels_are_rejected(#[case] level: Value) {
    let error = parse_rules(rules_with(&[(RULE_IDS[1], level)])).expect_err("bad level fails");
    assert!(error.is_data(), "invalid level is data error: {error}");
    assert!(
        error.to_string().contains("level must be"),
        "names level category: {error}"
    );
}

#[rstest]
#[case(json!(null))]
#[case(json!(true))]
#[case(json!(1))]
#[case(json!(-2))]
#[case(json!(1.5))]
#[case(json!("deny"))]
#[case(json!(["deny"]))]
#[case(json!({"agent-native.config.redundant-exception": {"level": "deny"}}))]
#[case(json!({"agent-native": {"config": {"redundant-exception": "deny"}}}))]
fn wrong_table_shapes_are_rejected(#[case] rules: Value) {
    let shape = rules.to_string();
    let error = parse_rules(rules).expect_err("wrong shape fails");
    assert!(error.is_data(), "{shape} is data error: {error}");
    assert!(
        error.to_string().contains("policy rules table"),
        "{shape} names table: {error}"
    );
}

#[rstest]
fn mixed_tables_reject_the_whole_table() {
    let mixed = rules_with(&[(RULE_IDS[1], json!("deny")), (RULE_IDS[2], json!("loud"))]);
    assert!(
        parse_rules(mixed).expect_err("mixed table fails").is_data(),
        "mixed is data error"
    );
    let unknown = rules_with(&[
        (RULE_IDS[1], json!("deny")),
        ("agent-native.config.typo", json!("warn")),
    ]);
    let error = parse_rules(unknown).expect_err("unknown key fails");
    assert!(
        error.to_string().contains("unknown rule identifier"),
        "names category: {error}"
    );
}

#[rstest]
#[case(PolicyMode::Off)]
#[case(PolicyMode::Warn)]
#[case(PolicyMode::Deny)]
fn invalid_rules_fail_in_every_mode_including_inactive_groups(#[case] mode: PolicyMode) {
    let rules = rules_with(&[
        ("agent-native.vocabulary.noncanonical-verb", json!("deny")),
        ("agent-native.global-options.unknown", json!("off")),
    ]);
    let error =
        parse_policy(&json!({ "mode": mode, "rules": rules })).expect_err("invalid rule fails");
    assert!(
        error.is_data(),
        "mode {mode} rejects invalid rules: {error}"
    );
}

#[rstest]
#[case(PolicyMode::Off)]
#[case(PolicyMode::Warn)]
fn valid_rules_for_inactive_groups_are_accepted(#[case] mode: PolicyMode) {
    let rules = rules_with(&[
        ("agent-native.vocabulary.noncanonical-verb", json!("off")),
        ("agent-native.vocabulary.noncanonical-flag", json!("deny")),
        ("agent-native.global-options.near-miss", json!("warn")),
        ("agent-native.global-options.value", json!("off")),
        ("agent-native.behaviour.destructive-bypass", json!("deny")),
        ("agent-native.output.json-missing", json!("warn")),
    ]);
    let parsed = parse_policy(&json!({ "mode": mode, "rules": rules }))
        .expect("valid inactive rules parse")
        .expect("policy");
    assert_eq!(parsed.rules.len(), 6, "six rules retained");
    assert_eq!(
        parsed
            .rules
            .level_for("agent-native.vocabulary.noncanonical-flag"),
        Some(PolicySeverity::Deny),
        "inactive level retained"
    );
}

#[rstest]
#[case(json!({ "rule": {} }))]
#[case(json!({ "mode": "warn", "rules": {}, "tolerance": "high" }))]
#[case(json!({ "mode": "strict", "rules": {} }))]
#[case(json!({ "mode": "warn", "rules": { "agent-native.config.redundant-exception": "deny" }, "exceptions": [{ "kind": "verb", "name": "get" }] }))]
fn sibling_keys_and_modes_keep_their_existing_failures(#[case] policy: Value) {
    let error = parse_policy(&policy).expect_err("existing strict failure remains");
    assert!(
        error.is_data(),
        "existing failure stays data error: {error}"
    );
}

#[rstest]
fn duplicate_rule_key_in_raw_json_is_rejected() {
    let raw = r#"{"agent-native.config.redundant-exception":"warn","agent-native.config.redundant-exception":"deny"}"#;
    let error = serde_json::from_str::<RuleLevels>(raw).expect_err("duplicate key fails");
    assert!(error.is_data(), "duplicate key is data error: {error}");
    assert!(
        error.to_string().contains("duplicate rule identifier"),
        "names category: {error}"
    );
}

#[rstest]
fn diagnostics_never_echo_raw_identifiers_or_levels() {
    let errors = [
        parse_rules(rules_with(&[(SECRET, json!("deny"))])).expect_err("unknown id"),
        parse_rules(rules_with(&[(RULE_IDS[0], json!(SECRET))])).expect_err("bad level"),
        parse_rules(Value::String(SECRET.to_owned())).expect_err("bad shape"),
        parse_rules(rules_with(&[(RULE_IDS[0], json!({"level": SECRET}))])).expect_err("nested"),
    ];
    for error in errors {
        let rendered = format!("{error} | {error:?}");
        assert!(
            !rendered.contains(SECRET),
            "diagnostic must not echo raw input: {rendered}"
        );
    }
    let checked = RuleLevels::try_new([(SECRET, PolicySeverity::Deny)]).expect_err("unknown id");
    assert_eq!(checked, RuleLevelError, "RuleLevelError is a unit category");
    assert!(
        !format!("{checked} | {checked:?}").contains(SECRET),
        "checked error does not echo"
    );
}

#[rstest]
fn resolution_and_advertisement_separate_levels_from_policy_projection() {
    let metadata = parse_policy(&json!({
        "mode": "warn",
        "exceptions": [{"kind": "verb", "name": "get", "reason": "legacy"}],
        "rules": {"agent-native.config.redundant-exception": "deny"}
    }))
    .expect("policy parses")
    .expect("policy");
    let plain = parse_policy(&json!({
        "mode": "warn",
        "exceptions": [{"kind": "verb", "name": "get", "reason": "legacy"}]
    }))
    .expect("policy without levels parses")
    .expect("policy");
    assert_eq!(
        metadata.advertisement(),
        plain.advertisement(),
        "advertisement ignores levels"
    );
    let (config, inputs) = metadata.resolve();
    assert_eq!(config.mode, PolicyMode::Warn, "resolved mode matches");
    assert_eq!(
        inputs
            .rule_levels()
            .level_for("agent-native.config.redundant-exception"),
        Some(PolicySeverity::Deny),
        "resolved inputs carry level"
    );
}
