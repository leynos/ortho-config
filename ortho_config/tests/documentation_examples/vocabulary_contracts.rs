//! Executable contract for the documented vocabulary policy example.
//!
//! `ortho_config` cannot depend on `cargo-orthohelp`'s policy types, so this
//! pins the documented shape structurally: the keys, the exception kind, and
//! the space-joined scope are what the implementation reads.

use anyhow::{Context, Result, ensure};
use ortho_config::toml;

use crate::documentation_examples::documented_example;

#[test]
fn the_vocabulary_exception_example_has_the_documented_policy_shape() -> Result<()> {
    // `ortho_config` cannot depend on `cargo-orthohelp`'s policy types, so this
    // pins the documented shape structurally: the keys, the exception kind, and
    // the space-joined scope are what the implementation reads.
    let example = documented_example("guide-check-vocabulary-exception")?;
    ensure!(
        example.language == "toml",
        "the exception example must stay a TOML fence"
    );
    let document: toml::Value = toml::from_str(&example.body)?;
    let policy = document
        .get("package")
        .and_then(|package| package.get("metadata"))
        .and_then(|metadata| metadata.get("ortho_config"))
        .and_then(|ortho| ortho.get("policy"))
        .context("the example must be a package metadata policy table")?;
    ensure!(
        policy.get("mode").and_then(toml::Value::as_str) == Some("deny"),
        "the example must show an enforcing mode"
    );
    let exceptions = policy
        .get("exceptions")
        .and_then(toml::Value::as_array)
        .context("the example must declare an exception array")?;
    let exception = exceptions
        .first()
        .context("the example must declare one exception")?;
    ensure!(
        exception.get("kind").and_then(toml::Value::as_str) == Some("verb"),
        "the example's exception must name a verb"
    );
    ensure!(
        exception.get("name").and_then(toml::Value::as_str) == Some("info"),
        "the example's exception must name `info`"
    );
    ensure!(
        exception.get("command_path").and_then(toml::Value::as_str) == Some("my-cli system info"),
        "the example's scope must be the space-joined command path"
    );
    ensure!(
        exception
            .get("reason")
            .and_then(toml::Value::as_str)
            .is_some_and(|reason| !reason.is_empty()),
        "the example must carry the mandatory reason"
    );
    Ok(())
}
