//! Executable contracts for examples in public documentation.

mod documentation_examples;

#[path = "documentation_examples/format_all.rs"]
mod format_all;

#[path = "documentation_examples/static_contracts.rs"]
mod static_contracts;

use anyhow::{Context, Result, ensure};
use camino::Utf8PathBuf;
use cap_std::{ambient_authority, fs::Dir};
use documentation_examples::{documented_example, load_documented_examples};
use figment::Figment;
use ortho_config::{AgentContext, CsvEnv, MapEnv, toml};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::sync::Arc;

const EXPECTED_EXAMPLE_IDS: &[&str] = &[
    "api-guide-agent-context-constructor",
    "api-guide-agent-context-json",
    "api-guide-policy-report-constructors",
    "api-guide-policy-report-json",
    "api-guide-output-policy",
    "guide-agent-context",
    "guide-alias-derive",
    "guide-alias-install",
    "guide-behaviour-metadata",
    "guide-boolean-override",
    "guide-cargo-derive-dependencies",
    "guide-cargo-derive-merge",
    "guide-cargo-derive-subcommand",
    "guide-cargo-error-hints",
    "guide-cargo-external-subcommand",
    "guide-check-command",
    "guide-check-report",
    "guide-clap-only-parse",
    "guide-collection-file",
    "guide-collections",
    "guide-compose-layers-with-sources",
    "guide-csv-env-collision",
    "guide-csv-env-siblings",
    "guide-csv-env-with-source",
    "guide-discovery",
    "guide-errors",
    "guide-file",
    "guide-file-run",
    "guide-first-cli",
    "guide-hermetic-discovery",
    "guide-identifier-artefact",
    "guide-injected-working-directory",
    "guide-install",
    "guide-load-first-outcomes",
    "guide-localization",
    "guide-localization-ids",
    "guide-localization-ids-output",
    "guide-localization-isolation",
    "guide-localization-isolation-output",
    "guide-metrics-install",
    "guide-missing-values",
    "guide-missing-values-output",
    "guide-nested-requirements",
    "guide-orthohelp-command",
    "guide-orthohelp-bridge-cache-metrics",
    "guide-orthohelp-format-all",
    "guide-orthohelp-format-all-tree",
    "guide-orthohelp-metadata",
    "guide-output-metadata",
    "guide-policy-check",
    "guide-policy-ci",
    "guide-policy-config",
    "guide-policy-deny",
    "guide-profile-metadata",
    "guide-profile-redaction",
    "guide-profile-redaction-metadata",
    "guide-profiles",
    "guide-profiles-file",
    "guide-profiles-run",
    "guide-renderer-metadata",
    "guide-scoped-discovery",
    "guide-selected-subcommand-sources",
    "guide-skill-validation",
    "guide-skill-validation-output",
    "guide-source-aware-load",
    "guide-subcommand",
    "guide-subcommand-merge-sources",
    "guide-subcommand-sources",
    "guide-tracing",
    "guide-tracing-install",
    "guide-yaml",
    "guide-yaml-install",
    "migration-agent-context-profiles",
    "migration-boolean-file",
    "migration-boolean-run",
    "migration-cli-default-after",
    "migration-cli-default-before",
    "migration-cli-default-run",
    "migration-dependencies-after",
    "migration-dependencies-before",
    "migration-explicit-cli",
    "migration-explicit-cli-run",
    "migration-l10n-dependency",
    "migration-l10n-runtime",
    "migration-profile-precedence",
    "orthohelp-agent-context-en-gb",
    "orthohelp-readme-agent-context",
    "orthohelp-readme-cargo-metadata",
    "orthohelp-readme-all-formats",
    "orthohelp-readme-ir-two-locales",
    "orthohelp-readme-man-section",
    "orthohelp-readme-powershell",
    "orthohelp-readme-quick-start-ir",
    "orthohelp-readme-quick-start-man-ps",
    "orthohelp-readme-usage",
    "readme-binstall",
    "readme-cargo-derive-dependencies",
    "readme-cargo-derive-subcommand",
    "readme-install",
    "readme-main",
    "readme-run",
];

/// The crate packages the repository README directly, so there is no copy to
/// keep in step. `cargo package` copies a readme from outside the package
/// into the crate root, and a second `ortho_config/README.md` would collide
/// with it.
#[test]
fn published_crate_packages_the_repository_readme() -> Result<()> {
    let repository = Dir::open_ambient_dir(repository_root().as_std_path(), ambient_authority())?;
    let manifest: toml::Value =
        toml::from_str(&repository.read_to_string("ortho_config/Cargo.toml")?)
            .context("parse the ortho_config manifest")?;
    let readme = manifest
        .get("package")
        .and_then(|package| package.get("readme"))
        .and_then(toml::Value::as_str);
    ensure!(
        readme == Some("../README.md"),
        "ortho_config should package the repository README, got {readme:?}"
    );
    ensure!(
        !repository.exists("ortho_config/README.md"),
        "remove ortho_config/README.md; the crate packages the repository README"
    );
    Ok(())
}

/// Both Cargo subcommand recipes name the crates and binary the template uses.
#[test]
fn cargo_derive_dependency_recipes_are_complete() -> Result<()> {
    for id in [
        "readme-cargo-derive-dependencies",
        "guide-cargo-derive-dependencies",
    ] {
        let recipe = documented_example(id)?;
        ensure!(recipe.language == "toml", "{id} should be TOML");
        let manifest: toml::Value =
            toml::from_str(&recipe.body).with_context(|| format!("parse {id}"))?;
        let package = manifest
            .get("package")
            .and_then(toml::Value::as_table)
            .with_context(|| format!("{id} should declare a package"))?;
        ensure!(
            package.get("name").and_then(toml::Value::as_str) == Some("cargo-demo"),
            "{id} should name the installed binary cargo-demo"
        );
        ensure!(
            package
                .get("version")
                .and_then(toml::Value::as_str)
                .is_some(),
            "{id} should declare a package version"
        );
        ensure!(
            package.get("edition").and_then(toml::Value::as_str) == Some("2024"),
            "{id} should select the 2024 edition so the published program compiles"
        );
        let dependencies = manifest
            .get("dependencies")
            .and_then(toml::Value::as_table)
            .with_context(|| format!("{id} should declare dependencies"))?;
        for dependency in [
            "ortho_config",
            "clap",
            "serde",
            "tracing",
            "tracing-subscriber",
        ] {
            ensure!(
                dependencies.contains_key(dependency),
                "{id} should declare {dependency}"
            );
        }
        let clap_features = dependencies
            .get("clap")
            .and_then(|clap| clap.get("features"))
            .and_then(toml::Value::as_array)
            .is_some_and(|features| {
                features
                    .iter()
                    .any(|feature| feature.as_str() == Some("derive"))
            });
        ensure!(clap_features, "{id} should enable clap's derive feature");
    }
    Ok(())
}

/// crates.io and docs.rs render the README away from the repository, so a
/// relative link would resolve against the wrong base.
#[test]
fn repository_readme_links_are_absolute() -> Result<()> {
    let repository = Dir::open_ambient_dir(repository_root().as_std_path(), ambient_authority())?;
    let readme = repository.read_to_string("README.md")?;
    let relative: Vec<&str> = link_targets(&readme)
        .filter(|target| !(target.starts_with("https://") || target.starts_with('#')))
        .collect();
    ensure!(
        relative.is_empty(),
        "README links must be absolute: {relative:?}"
    );
    Ok(())
}

/// Targets of inline links (`](target)`) and reference definitions
/// (`[label]: target`), ignoring any link title.
fn link_targets(markdown: &str) -> impl Iterator<Item = &str> {
    let inline = markdown
        .split("](")
        .skip(1)
        .filter_map(|rest| rest.split([')', ' ']).next());
    let references = markdown.lines().filter_map(|line| {
        let (label, target) = line.strip_prefix('[')?.split_once("]: ")?;
        (!label.is_empty()).then(|| target.split(' ').next().unwrap_or_default())
    });
    inline.chain(references)
}

/// Every fenced block in the public documents carries a registered,
/// unique `tested-example` identifier, so no example escapes the contracts.
#[test]
fn every_documented_fence_has_a_known_unique_identifier() -> Result<()> {
    let examples = load_documented_examples()?;
    let actual = examples
        .iter()
        .map(|example| example.id.as_str())
        .collect::<BTreeSet<_>>();
    let expected = EXPECTED_EXAMPLE_IDS
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    ensure!(
        actual == expected,
        "documented example registry drifted\nexpected: {expected:#?}\nactual: {actual:#?}"
    );
    Ok(())
}

/// The nested-environment examples are executable contracts: the sibling body
/// must load every variable it lists, and the collision body must be the
/// leading text of the diagnostic a scalar/object conflict reports.
#[test]
fn nested_environment_examples_match_the_provider() -> Result<()> {
    let siblings = documented_example("guide-csv-env-siblings")?;
    ensure!(
        siblings.language == "plaintext",
        "guide-csv-env-siblings should be a plaintext example"
    );
    let source = variables_from(&siblings.body)?;
    let settings: NestedSettings = Figment::from(
        CsvEnv::prefixed("APP_")
            .split("__")
            .with_source(Arc::new(source)),
    )
    .extract()
    .context("extract the documented sibling example")?;
    ensure!(
        settings.database.url == "postgres://localhost/app",
        "the documented sibling URL should load: got {:?}",
        settings.database.url
    );
    ensure!(
        settings.database.pool_size == 8,
        "the documented sibling pool size should load: got {}",
        settings.database.pool_size
    );

    let collision = documented_example("guide-csv-env-collision")?;
    ensure!(
        collision.language == "plaintext",
        "guide-csv-env-collision should be a plaintext example"
    );
    let collision_source = Arc::new(
        MapEnv::new()
            .with_var("APP_DATABASE", "postgres://localhost/app")
            .with_var("APP_DATABASE__URL", "postgres://localhost/app"),
    );
    let error = Figment::from(
        CsvEnv::prefixed("APP_")
            .split("__")
            .with_source(collision_source),
    )
    .extract::<NestedSettings>()
    .expect_err("a scalar parent and an object child must conflict");
    let message = error.to_string();
    ensure!(
        message.starts_with(collision.body.trim()),
        "the documented collision diagnostic drifted: {message}"
    );
    Ok(())
}

/// Parse the `KEY=value` lines of a documented environment listing.
fn variables_from(body: &str) -> Result<MapEnv> {
    let mut source = MapEnv::new();
    for line in body.lines().filter(|line| !line.trim().is_empty()) {
        let (key, value) = line
            .split_once('=')
            .with_context(|| format!("environment example line has no assignment: {line}"))?;
        source.insert(key.trim(), value.trim());
    }
    Ok(source)
}

#[derive(Debug, Deserialize)]
struct NestedSettings {
    database: NestedDatabase,
}

#[derive(Debug, Deserialize)]
struct NestedDatabase {
    url: String,
    pool_size: u32,
}

#[test]
fn configuration_files_deserialize_with_the_documented_shapes() -> Result<()> {
    let file = parse_toml("guide-file")?;
    ensure!(file.get("host").and_then(toml::Value::as_str) == Some("0.0.0.0"));
    ensure!(file.get("port").and_then(toml::Value::as_integer) == Some(9000));
    ensure!(file.get("log_level").and_then(toml::Value::as_str) == Some("debug"));

    let collections = parse_toml("guide-collection-file")?;
    let workers = collections
        .get("workers")
        .context("workers should exist")?
        .as_array()
        .context("workers should be an array of tables")?;
    ensure!(workers.len() == 2);
    let first_worker = workers.first().context("first worker should exist")?;
    let second_worker = workers.get(1).context("second worker should exist")?;
    ensure!(first_worker.get("name").and_then(toml::Value::as_str) == Some("queue-a"));
    ensure!(
        second_worker
            .get("concurrency")
            .and_then(toml::Value::as_integer)
            == Some(2)
    );
    let labels = collections.get("labels").context("labels should exist")?;
    ensure!(labels.get("region").and_then(toml::Value::as_str) == Some("eu-west"));
    Ok(())
}

#[test]
fn agent_context_json_matches_the_runtime_default() -> Result<()> {
    let example = documented_example("guide-agent-context")?;
    ensure!(example.language == "json");
    let documented: AgentContext = ortho_config::serde_json::from_str(&example.body)?;
    ensure!(documented == AgentContext::new("acme"));
    Ok(())
}

#[cfg(feature = "yaml")]
#[test]
fn yaml_example_uses_yaml_1_2_string_semantics() -> Result<()> {
    let example = documented_example("guide-yaml")?;
    ensure!(example.language == "yaml");
    let provider = ortho_config::file::SaphyrYaml::string("guide.yaml", &example.body);
    let value = ortho_config::figment::Figment::from(provider)
        .extract::<ortho_config::serde_json::Value>()?;
    ensure!(
        value
            .get("enabled")
            .and_then(ortho_config::serde_json::Value::as_str)
            == Some("yes")
    );
    ensure!(
        value
            .get("mode")
            .and_then(ortho_config::serde_json::Value::as_str)
            == Some("on")
    );
    ensure!(
        value
            .get("port")
            .and_then(ortho_config::serde_json::Value::as_u64)
            == Some(8080)
    );
    Ok(())
}

#[test]
fn documented_en_gb_agent_context_command_matches_cli_contract() -> Result<()> {
    let example = documented_example("orthohelp-agent-context-en-gb")?;
    ensure!(example.language == "bash");
    ensure!(
        example.body
            == "cargo orthohelp \\\n  --package my_app \\\n  --locale en-GB \\\n  --format agent-context \\\n  --out-dir target/orthohelp\n",
        "agent-context en-GB command contract drifted: {:?}",
        example.body,
    );
    Ok(())
}

#[test]
fn documented_orthohelp_command_matches_cli_contract() -> Result<()> {
    let example = documented_example("guide-orthohelp-command")?;
    ensure!(example.language == "console");
    ensure!(
        example.body == "cargo orthohelp --package hello_world --format agent-context\n",
        "cargo-orthohelp command contract drifted"
    );

    Ok(())
}

fn parse_toml(id: &str) -> Result<toml::Value> {
    let example = documented_example(id)?;
    ensure!(example.language == "toml", "{id} should be TOML");
    toml::from_str(&example.body).with_context(|| format!("parse {id}"))
}

fn repository_root() -> Utf8PathBuf {
    Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}
