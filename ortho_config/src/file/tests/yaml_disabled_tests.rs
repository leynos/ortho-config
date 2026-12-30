//! Behaviour of a build without the `yaml` feature.
//!
//! The only code that exists in that shape alone is the disabled-feature error
//! in the file parser. These tests run in the pass that builds without
//! `serde-saphyr`, where a YAML path must be refused with a message naming the
//! feature, not parsed as TOML or silently ignored.

use anyhow::{Result, ensure};
use rstest::rstest;
use std::path::Path;

use crate::file::parser::parse_config_by_format;

#[rstest]
#[case("config.yaml")]
#[case("config.yml")]
#[case("CONFIG.YAML")]
fn yaml_feature_disabled_refuses_yaml_paths(#[case] name: &str) -> Result<()> {
    let outcome = parse_config_by_format(Path::new(name), "recipient: world");

    let Err(error) = outcome else {
        anyhow::bail!("expected {name} to be refused without the yaml feature");
    };
    let message = error.to_string();
    ensure!(
        message.contains("yaml feature disabled"),
        "expected the disabled-feature message for {name}, got {message:?}"
    );
    Ok(())
}
