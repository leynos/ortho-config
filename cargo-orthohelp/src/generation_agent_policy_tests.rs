//! Tests that generated agent context is independent of configured rule levels.

use serde_json::{Value, json};

use super::*;
use crate::cli_test_support::{self, PackageRoot};
use crate::policy::config::PolicyConfigMetadata;
use crate::policy::{PolicyMode, PolicySeverity};
use crate::schema::DocMetadata;
use rstest::{fixture, rstest};

#[fixture]
fn package_root() -> PackageRoot {
    PackageRoot::new()
}

fn minimal_doc_metadata() -> DocMetadata {
    serde_json::from_value(json!({
        "ir_version": "2.0", "app_name": "demo", "bin_name": null, "about_id": "demo-about",
        "synopsis_id": null,
        "sections": {"headings_ids": {
            "name": "ortho.headings.name", "synopsis": "ortho.headings.synopsis",
            "description": "ortho.headings.description", "options": "ortho.headings.options",
            "environment": "ortho.headings.environment", "files": "ortho.headings.files",
            "precedence": "ortho.headings.precedence", "exit_status": "ortho.headings.exit_status",
            "examples": "ortho.headings.examples", "see_also": "ortho.headings.see_also"
        }, "examples": [], "links": [], "notes": []},
        "fields": [], "subcommands": [], "windows": null
    }))
    .expect("minimal document deserializes")
}

fn metadata_with(rules: Value) -> PolicyConfigMetadata {
    let mut policy = json!({
        "mode": "warn",
        "exceptions": [{"kind": "verb", "name": "get", "reason": "legacy surface"}]
    });
    if !rules.is_null() {
        policy
            .as_object_mut()
            .expect("policy object")
            .insert("rules".to_owned(), rules);
    }
    PolicyConfigMetadata::from_package_metadata(&json!({"ortho_config": {"policy": policy}}))
        .expect("metadata fixture parses")
        .expect("policy present")
}

fn context_for(
    package_root: &PackageRoot,
    policy: PolicyConfigMetadata,
) -> ortho_config::AgentContext {
    let mut selection = cli_test_support::selection_with_locales(package_root.path.clone(), None);
    selection.policy = Some(policy);
    let doc_metadata = minimal_doc_metadata();
    let context = GenerationContext {
        selection: &selection,
        doc_metadata: &doc_metadata,
        out_dir: &selection.target_directory,
        summary_localizer: None,
    };
    build_agent_context(&context).expect("agent context builds")
}

#[rstest]
fn configured_levels_do_not_change_generated_agent_context(package_root: PackageRoot) {
    let baseline = context_for(&package_root, metadata_with(Value::Null));
    let configured = context_for(
        &package_root,
        metadata_with(json!({
            "agent-native.config.redundant-exception": "deny",
            "agent-native.vocabulary.noncanonical-verb": "off"
        })),
    );
    assert_eq!(
        configured, baseline,
        "levels must not reach generated agent context"
    );
    assert_eq!(
        configured.policy.agent_native,
        ortho_config::agent_context::PolicyMode::Warn,
        "configured mode advertised"
    );
    assert_eq!(
        configured.policy.exceptions.len(),
        1,
        "configured exceptions advertised"
    );
}

#[rstest]
fn advertisement_projects_only_mode_and_exceptions(package_root: PackageRoot) {
    let with_levels = PolicyConfigMetadata::from_package_metadata(&json!({
        "ortho_config": {"policy": {"mode": "deny", "rules": {"agent-native.config.malformed-exception": "warn"}}}
    }))
    .expect("metadata parses")
    .expect("policy present");
    let without_levels = PolicyConfigMetadata::from_package_metadata(&json!({
        "ortho_config": {"policy": {"mode": "deny"}}
    }))
    .expect("metadata without levels parses")
    .expect("policy present");
    let configured = context_for(&package_root, with_levels);
    let baseline = context_for(&package_root, without_levels);
    assert_eq!(
        configured.policy, baseline.policy,
        "advertised policy identical"
    );
    assert_eq!(
        configured.commands, baseline.commands,
        "levels do not affect commands"
    );
    let metadata = metadata_with(json!({"agent-native.config.redundant-exception": "deny"}));
    let advertisement = metadata.advertisement();
    let (config, inputs) = metadata.resolve();
    assert_eq!(
        inputs
            .rule_levels()
            .level_for("agent-native.config.redundant-exception"),
        Some(PolicySeverity::Deny),
        "resolution carries level"
    );
    assert_eq!(
        config, advertisement,
        "resolved config matches advertisement"
    );
    assert_eq!(
        advertisement.mode,
        PolicyMode::Warn,
        "advertisement preserves mode"
    );
}
