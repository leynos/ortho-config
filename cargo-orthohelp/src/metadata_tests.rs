//! Tests for the binary's Cargo metadata policy path.

use cargo_metadata::Package;
use rstest::rstest;
use serde_json::{Value, json};

use super::parse_ortho_config_metadata;
use crate::error::OrthohelpError;
use crate::policy::config::PolicyConfigMetadata;
use crate::policy::{PolicyMode, PolicySeverity};

const SECRET: &str = "sentinel-metadata-do-not-echo-42b1";

fn package_with_policy(policy: &Value) -> Package {
    serde_json::from_value(json!({
        "name": "fixture", "version": "0.1.0", "id": "path+file:///fixture#0.1.0",
        "source": null, "description": null, "dependencies": [], "license": null,
        "license_file": null, "targets": [], "features": {}, "manifest_path": "/fixture/Cargo.toml",
        "readme": null, "repository": null, "homepage": null, "documentation": null,
        "metadata": { "ortho_config": { "policy": policy } }, "links": null, "publish": null,
        "default_run": null, "rust_version": null
    }))
    .expect("package fixture JSON deserializes")
}

#[rstest]
fn metadata_path_accepts_valid_rules_and_matches_direct_parser() {
    let package = package_with_policy(&json!({
        "mode": "warn",
        "rules": {
            "agent-native.config.redundant-exception": "deny",
            "agent-native.vocabulary.noncanonical-verb": "off"
        }
    }));
    let parsed = parse_ortho_config_metadata(&package).expect("valid rules parse");
    let policy = parsed.policy.expect("policy present");
    assert_eq!(policy.mode, PolicyMode::Warn, "mode preserved");
    assert_eq!(
        policy
            .rules
            .level_for("agent-native.config.redundant-exception"),
        Some(PolicySeverity::Deny),
        "configured level retained"
    );
    assert_eq!(
        policy
            .rules
            .level_for("agent-native.vocabulary.noncanonical-verb"),
        Some(PolicySeverity::Off),
        "inactive level retained"
    );
    let direct = PolicyConfigMetadata::from_package_metadata(&package.metadata)
        .expect("direct parse")
        .expect("policy");
    assert_eq!(direct, policy, "binary and library metadata paths agree");
}

#[rstest]
fn metadata_path_rejects_invalid_rules_without_echoing_raw_values() {
    let package = package_with_policy(&json!({
        "mode": "off",
        "rules": {
            "agent-native.config.redundant-exception": "loud",
            "agent-native.config.typo": SECRET
        }
    }));
    let error = parse_ortho_config_metadata(&package).expect_err("invalid rules fail");
    assert!(
        matches!(error, OrthohelpError::MetadataJson(_)),
        "invalid rules are metadata JSON error: {error}"
    );
    assert!(
        !format!("{error} | {error:?}").contains(SECRET),
        "metadata error does not echo raw input"
    );
    let direct = PolicyConfigMetadata::from_package_metadata(&package.metadata)
        .expect_err("direct parse fails");
    assert!(
        direct.is_data(),
        "direct parser rejection is data error: {direct}"
    );
}

#[rstest]
fn metadata_path_preserves_absent_policy_default() {
    let package: Package = serde_json::from_value(json!({
        "name": "fixture", "version": "0.1.0", "id": "path+file:///fixture#0.1.0",
        "source": null, "description": null, "dependencies": [], "license": null,
        "license_file": null, "targets": [], "features": {}, "manifest_path": "/fixture/Cargo.toml",
        "readme": null, "repository": null, "homepage": null, "documentation": null,
        "metadata": {}, "links": null, "publish": null, "default_run": null, "rust_version": null
    }))
    .expect("package fixture without metadata deserializes");
    let parsed = parse_ortho_config_metadata(&package).expect("absent policy parses");
    assert!(parsed.policy.is_none(), "absent policy remains absent");
}
