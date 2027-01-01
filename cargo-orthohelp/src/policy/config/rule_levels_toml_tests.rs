//! TOML materialization tests for per-rule policy levels.

use rstest::rstest;
use serde_json::{Value, json};

use super::PolicyConfigMetadata;
use crate::policy::PolicySeverity;

fn parse_toml(document: &str) -> Value {
    let root: ortho_config::toml::Value =
        ortho_config::toml::from_str(document).expect("TOML parses");
    let json = serde_json::to_value(root).expect("TOML serializes");
    json.get("package")
        .and_then(|p| p.get("metadata"))
        .cloned()
        .expect("package.metadata")
}

fn parse_metadata(document: &str) -> Result<Option<PolicyConfigMetadata>, serde_json::Error> {
    PolicyConfigMetadata::from_package_metadata(&parse_toml(document))
}

#[rstest]
fn inline_and_subtable_rules_toml_are_equivalent() {
    let inline = r#"
[package.metadata.ortho_config.policy]
mode = "deny"
rules = { "agent-native.config.redundant-exception" = "deny", "agent-native.config.duplicate-exception" = "warn" }
"#;
    let subtable = r#"
[package.metadata.ortho_config.policy]
mode = "deny"

[package.metadata.ortho_config.policy.rules]
"agent-native.config.redundant-exception" = "deny"
"agent-native.config.duplicate-exception" = "warn"
"#;
    let inline_metadata = parse_metadata(inline)
        .expect("inline rules parse")
        .expect("policy");
    let subtable_metadata = parse_metadata(subtable)
        .expect("subtable rules parse")
        .expect("policy");
    assert_eq!(
        inline_metadata, subtable_metadata,
        "inline and subtable TOML equivalent"
    );
    assert_eq!(
        inline_metadata
            .rules
            .level_for("agent-native.config.redundant-exception"),
        Some(PolicySeverity::Deny),
        "quoted key configures deny"
    );
}

#[rstest]
fn unquoted_dotted_key_is_valid_toml_rejected_by_the_policy_parser() {
    let unquoted = r#"
[package.metadata.ortho_config.policy.rules]
agent-native.config.redundant-exception = "deny"
"#;
    let _: ortho_config::toml::Value =
        ortho_config::toml::from_str(unquoted).expect("dotted key is valid TOML");
    let error = parse_metadata(unquoted).expect_err("nested table rejected by policy parser");
    assert!(error.is_data(), "nested table is data error: {error}");
    assert!(
        error.to_string().contains("unknown rule identifier"),
        "fails as unknown identifier: {error}"
    );
}

#[rstest]
fn duplicate_toml_key_fails_upstream_while_materialized_json_last_wins() {
    let duplicate = "[package.metadata.ortho_config.policy]\nmode = \"deny\"\nmode = \"deny\"\n";
    let error = ortho_config::toml::from_str::<ortho_config::toml::Value>(duplicate)
        .expect_err("duplicate TOML key fails");
    assert!(
        error.to_string().contains("duplicate"),
        "TOML reports duplicate: {error}"
    );
    let raw = r#"{"mode":"deny","rules":{"agent-native.config.redundant-exception":"deny","agent-native.config.redundant-exception":"warn"}}"#;
    let policy: Value = serde_json::from_str(raw).expect("JSON parses last-wins");
    let parsed =
        PolicyConfigMetadata::from_package_metadata(&json!({"ortho_config":{"policy":policy}}))
            .expect("materialized JSON collapses duplicates")
            .expect("policy");
    assert_eq!(
        parsed
            .rules
            .level_for("agent-native.config.redundant-exception"),
        Some(PolicySeverity::Warn),
        "last value wins"
    );
}
