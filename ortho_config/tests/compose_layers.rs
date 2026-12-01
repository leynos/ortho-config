//! Compose-layer builder coverage for derive-generated helpers, plus direct
//! discovery-level coverage of `ConfigDiscovery::compose_layers`.

use anyhow::{Context as _, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use ortho_config::{
    MapEnv, MergeLayer, MergeProvenance, OrthoConfig, SharedEnvSource, SharedScanEnvSource,
};
use rstest::rstest;
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Arc};

#[path = "support/hermetic_env.rs"]
mod hermetic_env;
#[path = "support/layer_assertions.rs"]
mod layer_assertions;

use hermetic_env::hermetic;
#[path = "support/scoped_fixtures.rs"]
#[expect(dead_code, reason = "write_config serves sibling suites")]
mod scoped_fixtures;

mod discovery_compose_layers {
    //! `ConfigDiscovery::compose_layers` pinned at its own API.
    //!
    //! The derive-generated route is covered end to end in `extends.rs`, which
    //! builds a three-file chain and asserts the merged result; these cases
    //! assert the *returned layer stack itself* — count, order, and paths — so
    //! a regression in chain composition is named at its source instead of
    //! surfacing as a distant merge mismatch, and so the error partition is
    //! pinned for the required, optional, invalid, and broken-chain outcomes.

    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use anyhow::{Context as _, Result, anyhow, ensure};
    use cap_std::{ambient_authority, fs::Dir};
    use ortho_config::{AutomaticMode, ConfigDiscovery, DiscoveryScope, MapEnv};
    // Only the feature-gated deferred-format cases inspect the error variant.
    #[cfg(any(feature = "json5", feature = "yaml"))]
    use ortho_config::OrthoError;

    use crate::layer_assertions::{assert_layer_path, merge_layers};
    use crate::scoped_fixtures::write_body;

    /// One file to write into a test's temporary directory.
    ///
    /// Grouped rather than passed as two positional strings: the name and the
    /// contents travel together, and a reader cannot transpose them.
    #[derive(Clone, Copy)]
    struct Fixture<'a> {
        /// File name; its extension selects the parser under test.
        name: &'a str,
        /// Exact contents written to the file.
        contents: &'a str,
    }

    /// Write a fixture through a capability handle, per the repository's
    /// filesystem policy: the handle names the directory it may touch.
    fn write_file(dir: &Path, fixture: Fixture<'_>) -> Result<PathBuf> {
        let cap = Dir::open_ambient_dir(dir, ambient_authority())
            .context("open the temporary directory")?;
        cap.write(fixture.name, fixture.contents.as_bytes())
            .context("write the fixture")?;
        Ok(dir.join(fixture.name))
    }

    /// Discovery reading nothing but the paths a test hands it.
    ///
    /// `XDG_CONFIG_DIRS` is pinned to a base that holds no configuration:
    /// with the variable absent (or separator-only), the Unix XDG rung falls
    /// back to `/etc/xdg`, and a host carrying `/etc/xdg/<name>/config.toml`
    /// would load it ahead of the fixtures. `discovery_telemetry.rs` applies
    /// the same guard.
    fn isolated_builder(name: &str) -> ortho_config::ConfigDiscoveryBuilder {
        ConfigDiscovery::builder(name)
            .clear_project_roots()
            .env_source(Arc::new(
                MapEnv::new().with_var("XDG_CONFIG_DIRS", "/nonexistent/ortho-config-test-xdg"),
            ))
    }

    fn layer_file_names(layers: &[ortho_config::MergeLayer<'static>]) -> Vec<String> {
        layers
            .iter()
            .filter_map(|layer| layer.path())
            .filter_map(|path| path.file_name())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn an_extends_chain_returns_one_layer_per_file_base_first() -> Result<()> {
        let dir = tempfile::tempdir()?;
        write_file(
            dir.path(),
            Fixture {
                name: "parent.toml",
                contents: "retries = 2\n",
            },
        )?;
        let child = write_file(
            dir.path(),
            Fixture {
                name: "app.toml",
                contents: "extends = \"parent.toml\"\nretries = 3\n",
            },
        )?;

        let outcome = isolated_builder("demo")
            .add_required_path(&child)
            .build()
            .compose_layers();

        ensure!(
            outcome.required_errors.is_empty() && outcome.optional_errors.is_empty(),
            "chain should compose without errors: {:?} / {:?}",
            outcome.required_errors,
            outcome.optional_errors,
        );
        let names = layer_file_names(&outcome.value);
        ensure!(
            names == ["parent.toml", "app.toml"],
            "layers should be one per file, base first: {names:?}",
        );
        Ok(())
    }

    #[test]
    fn a_missing_required_candidate_partitions_as_required() {
        let outcome = isolated_builder("demo")
            .add_required_path(Path::new("/nonexistent/required.toml"))
            .build()
            .compose_layers();

        assert!(outcome.value.is_empty(), "no layers should be returned");
        assert_eq!(outcome.required_errors.len(), 1);
        assert!(outcome.optional_errors.is_empty());
    }

    #[test]
    fn a_missing_optional_candidate_is_not_an_error() {
        let outcome = isolated_builder("demo")
            .add_explicit_path(Path::new("/nonexistent/optional.toml"))
            .build()
            .compose_layers();

        assert!(outcome.value.is_empty());
        assert!(outcome.required_errors.is_empty());
        assert!(outcome.optional_errors.is_empty());
    }

    #[test]
    fn an_unparsable_optional_candidate_partitions_as_optional() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let broken = write_file(
            dir.path(),
            Fixture {
                name: "broken.toml",
                contents: "this is not toml = = =\n",
            },
        )?;

        let outcome = isolated_builder("demo")
            .add_explicit_path(&broken)
            .build()
            .compose_layers();

        ensure!(outcome.value.is_empty(), "no layers should be returned");
        ensure!(outcome.required_errors.is_empty());
        ensure!(outcome.optional_errors.len() == 1);
        Ok(())
    }

    /// A malformed file of a deferred format is a `File` error in composition.
    ///
    /// JSON5 and YAML providers defer their parse until the Figment is queried,
    /// so a malformed selected file reaches chain extraction rather than the
    /// parser. That must still be a `File` error naming the path: reporting it
    /// as `Merge` would lose the path and contradict `load_first`, which
    /// reports the same file as `File`. The derive's `compose_layers()` uses
    /// this route, so a `Merge` here would reach every derived consumer.
    ///
    /// The check is shared because the two providers reach the same extraction
    /// through different backends: a fix that special-cased one provider's
    /// error type would leave the other reporting `Merge`, and the two cases
    /// must keep asserting exactly the same contract.
    #[cfg(any(feature = "json5", feature = "yaml"))]
    fn assert_malformed_deferred_composes_as_file(fixture: Fixture<'_>) -> Result<()> {
        let name = fixture.name;
        let dir = tempfile::tempdir()?;
        let broken = write_file(
            dir.path(),
            Fixture {
                name,
                contents: fixture.contents,
            },
        )?;

        let outcome = isolated_builder("demo")
            .add_required_path(&broken)
            .build()
            .compose_layers();

        ensure!(
            outcome.value.is_empty(),
            "a malformed file must contribute no layers"
        );
        let error = outcome
            .required_errors
            .first()
            .ok_or_else(|| anyhow!("the malformed selector should be a required error"))?;
        ensure!(
            matches!(error.as_ref(), OrthoError::File { path, .. } if path.ends_with(name)),
            "expected a file error naming {name}, got {error:?}"
        );
        Ok(())
    }

    #[cfg(feature = "json5")]
    #[test]
    fn a_malformed_json5_composes_as_a_file_error() -> Result<()> {
        assert_malformed_deferred_composes_as_file(Fixture {
            name: "broken.json5",
            contents: "{ value: ",
        })
    }

    #[cfg(feature = "yaml")]
    #[test]
    fn a_malformed_yaml_composes_as_a_file_error() -> Result<()> {
        assert_malformed_deferred_composes_as_file(Fixture {
            name: "broken.yaml",
            contents: "value: [\n",
        })
    }

    #[test]
    fn a_broken_extends_chain_partitions_as_required() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let child = write_file(
            dir.path(),
            Fixture {
                name: "app.toml",
                contents: "extends = \"absent-parent.toml\"\n",
            },
        )?;

        let outcome = isolated_builder("demo")
            .add_required_path(&child)
            .build()
            .compose_layers();

        ensure!(outcome.value.is_empty(), "no layers should be returned");
        ensure!(
            outcome.required_errors.len() == 1,
            "the broken chain should be a required failure: {:?}",
            outcome.required_errors,
        );
        Ok(())
    }

    #[test]
    fn scoped_first_wins_keeps_only_the_preferred_candidate() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let home = dir.path().join("home");
        // Two candidates in one scope, both loadable: the XDG location the
        // candidate list prefers, and the dotfile fallback behind it. A mode
        // that loaded every applicable file would return both layers and let
        // the fallback's value override, so the layer count and the merged
        // value together are what distinguish first-wins from stacking here.
        let preferred = home.join(".config/demo/config.toml");
        let fallback = home.join(".demo.toml");
        write_body(&preferred, "value = 1\n")?;
        write_body(&fallback, "value = 2\n")?;

        // `env_source` replaces rather than merges, so the isolation variable
        // has to travel in the same map as `HOME`; a second `env_source` call
        // would drop it and let a host's `/etc/xdg/demo/config.toml` load
        // ahead of the fixtures.
        let outcome = ConfigDiscovery::builder("demo")
            .clear_project_roots()
            .env_source(Arc::new(
                MapEnv::new()
                    .with_var("XDG_CONFIG_DIRS", "/nonexistent/ortho-config-test-xdg")
                    .with_var("HOME", &home),
            ))
            .build()
            .compose_scoped_layers(AutomaticMode::FirstWins, &[DiscoveryScope::User]);

        ensure!(
            outcome.required_errors.is_empty() && outcome.optional_errors.is_empty(),
            "composing should not fail: {:?} / {:?}",
            outcome.required_errors,
            outcome.optional_errors,
        );
        let names = layer_file_names(&outcome.value);
        ensure!(
            names == ["config.toml"],
            "first-wins must contribute exactly the preferred candidate: {names:?}",
        );
        let only = outcome
            .value
            .first()
            .ok_or_else(|| anyhow!("first-wins must still return the one layer it loaded"))?;
        assert_layer_path(only, &preferred)?;
        let merged = merge_layers(outcome.value);
        ensure!(
            merged.get("value") == Some(&serde_json::json!(1)),
            "the preferred candidate's value must win, not the fallback's: {merged:?}",
        );
        // Guard the case itself: with only one candidate on disk the
        // assertions above would hold for a reader that never consulted the
        // candidate list at all.
        ensure!(
            preferred.exists() && fallback.exists(),
            "both candidates must be loadable, or the case proves nothing",
        );
        Ok(())
    }
}

#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "APP_")]
struct BuilderConfig {
    #[ortho_config(default = 7)]
    port: u16,
}

#[derive(Debug, Default, Deserialize, Serialize, OrthoConfig, PartialEq)]
#[ortho_config(prefix = "SOURCE_AWARE_")]
struct SourceAwareConfig {
    port: u16,
}

/// Write one selected configuration file through a directory capability.
///
/// The selector is explicit so the assertions do not depend on the test
/// process's current working directory or home configuration.
fn selected_file(root: &Path, contents: &str) -> Result<std::path::PathBuf> {
    let directory = Dir::open_ambient_dir(root, ambient_authority())
        .context("open composition fixture root")?;
    directory
        .write("selected.toml", contents.as_bytes())
        .context("write composition fixture")?;
    Ok(root.join("selected.toml"))
}

#[rstest]
fn compose_layers_collects_cli_env_and_file() -> Result<()> {
    let fixture = tempfile::tempdir().context("create composition fixture root")?;
    let file = selected_file(fixture.path(), "port = 2020")?;
    let discovery: SharedEnvSource = Arc::new(MapEnv::new().with_var("APP_CONFIG_PATH", &file));
    let merge: SharedScanEnvSource = Arc::new(MapEnv::new().with_var("APP_PORT", "3030"));
    let composition = BuilderConfig::compose_layers_from_iter_with_sources(
        ["prog", "--port", "4040"],
        discovery,
        merge,
    );
    let (layers, errors) = composition.into_parts();
    ensure!(
        errors.is_empty(),
        "expected composition without errors: {errors:?}"
    );
    let provenances: Vec<MergeProvenance> = layers.iter().map(MergeLayer::provenance).collect();
    ensure!(
        provenances
            == [
                MergeProvenance::Defaults,
                MergeProvenance::File,
                MergeProvenance::Environment,
                MergeProvenance::Cli,
            ],
        "unexpected provenance ordering: {provenances:?}"
    );
    let merged =
        BuilderConfig::merge_from_layers(layers.clone()).map_err(|error| anyhow::anyhow!(error))?;
    ensure!(merged.port == 4040, "CLI override should win");
    let file_layer = layers
        .iter()
        .find(|layer| layer.provenance() == MergeProvenance::File)
        .and_then(|layer| layer.path())
        .and_then(|path| path.file_name())
        .map(str::to_owned);
    ensure!(
        file_layer.as_deref() == Some("selected.toml"),
        "unexpected file layer: {file_layer:?}"
    );
    Ok(())
}

/// Exercise generated source-aware composition through its merged config value.
#[rstest]
fn source_aware_composition_uses_distinct_discovery_and_merge_sources() -> Result<()> {
    let directory = tempfile::tempdir().context("create the configuration directory")?;
    Dir::open_ambient_dir(directory.path(), ambient_authority())
        .context("open the configuration directory")?
        .write("selected.toml", "port = 3030")
        .context("write the selected file")?;

    // The injected XDG value prevents discovery from reaching the host's
    // /etc/xdg; the selector is absolute so no working directory is involved.
    let discovery_source: SharedEnvSource = Arc::new(
        MapEnv::new()
            .with_var(
                "SOURCE_AWARE_CONFIG_PATH",
                directory.path().join("selected.toml"),
            )
            .with_var("XDG_CONFIG_DIRS", "/nonexistent/ortho-config-test-xdg"),
    );
    let merge_source: SharedScanEnvSource =
        Arc::new(MapEnv::new().with_var("SOURCE_AWARE_PORT", "9000"));

    let composition = SourceAwareConfig::compose_layers_from_iter_with_sources(
        ["source-aware"],
        discovery_source,
        merge_source,
    );
    let (layers, errors) = composition.into_parts();
    ensure!(errors.is_empty(), "composition errors: {errors:?}");

    let file_layer_count = layers
        .iter()
        .filter(|layer| layer.provenance() == MergeProvenance::File)
        .count();
    ensure!(
        file_layer_count == 1,
        "the explicit selector should be the only file layer, got {file_layer_count}"
    );
    let selected_file = layers
        .iter()
        .find(|layer| layer.provenance() == MergeProvenance::File)
        .and_then(|layer| layer.path())
        .and_then(|path| path.file_name());
    ensure!(
        selected_file == Some("selected.toml"),
        "discovery should select the injected file, got {selected_file:?}"
    );

    let merged = SourceAwareConfig::merge_from_layers(layers)
        .map_err(|err| anyhow::anyhow!(err))
        .context("merge the composed layers")?;
    ensure!(
        merged.port == 9000,
        "the distinct merge source should override the file value, got {}",
        merged.port
    );
    Ok(())
}

#[rstest]
fn compose_layers_collects_cli_parse_errors() -> Result<()> {
    let fixture = tempfile::tempdir().context("create invalid CLI fixture root")?;
    let file = selected_file(fixture.path(), "# empty selected configuration\n")?;
    let discovery: SharedEnvSource = Arc::new(MapEnv::new().with_var("APP_CONFIG_PATH", &file));
    let merge: SharedScanEnvSource = Arc::new(MapEnv::new());
    let composition = BuilderConfig::compose_layers_from_iter_with_sources(
        ["prog", "--port", "not-a-number"],
        discovery,
        merge,
    );
    let (_layers, errors) = composition.into_parts();
    ensure!(
        !errors.is_empty(),
        "expected CLI parsing error during composition"
    );
    ensure!(errors.len() == 1, "expected a single CLI error: {errors:?}");
    Ok(())
}

#[rstest]
#[case::invalid_file(
    Some("port = \"file-not-a-number\""),
    None,
    [MergeProvenance::Defaults, MergeProvenance::File],
)]
#[case::invalid_environment(
    None,
    Some("env-not-a-number"),
    [MergeProvenance::Defaults, MergeProvenance::Environment],
)]
fn compose_layers_collects_env_and_file_errors(
    #[case] file_contents: Option<&str>,
    #[case] environment_port: Option<&str>,
    #[case] expected_provenance: [MergeProvenance; 2],
) -> Result<()> {
    let fixture = tempfile::tempdir().context("create invalid layers fixture root")?;
    let discovery_map = if let Some(contents) = file_contents {
        let file = selected_file(fixture.path(), contents)?;
        MapEnv::new().with_var("APP_CONFIG_PATH", &file)
    } else {
        MapEnv::new()
    };
    let merge_map =
        environment_port.map_or_else(MapEnv::new, |port| MapEnv::new().with_var("APP_PORT", port));
    let discovery_source: SharedEnvSource = Arc::new(discovery_map);
    let merge_source: SharedScanEnvSource = Arc::new(merge_map);
    let composition = BuilderConfig::compose_layers_from_iter_with_sources(
        ["prog"],
        discovery_source,
        merge_source,
    );
    let (layers, errors) = composition.into_parts();
    let provenances: Vec<MergeProvenance> = layers.iter().map(MergeLayer::provenance).collect();
    ensure!(
        provenances.starts_with(&expected_provenance),
        "unexpected provenance prefix: {provenances:?}"
    );
    let merged = BuilderConfig::merge_from_layers(layers.clone());
    ensure!(merged.is_err(), "expected malformed layer merge to fail");
    let aggregated = ortho_config::declarative::LayerComposition::new(layers, errors)
        .into_merge_result(BuilderConfig::merge_from_layers);
    ensure!(
        aggregated.is_err(),
        "expected aggregated malformed merge to fail"
    );
    Ok(())
}

/// A configuration with exactly one field.
///
/// The single field is what makes this a regression test rather than a
/// duplicate of `compose_layers_collects_cli_env_and_file`: the defect it pins
/// only appears when the sanitized CLI object can equal the defaults object
/// field for field, which a one-field struct reaches as soon as the user
/// restates the default.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "APP_")]
struct SingleFieldConfig {
    #[ortho_config(default = false)]
    excited: bool,
}

/// One row of the CLI-layer presence matrix for [`SingleFieldConfig`].
///
/// `cli_args` supplies the command line; `expected_provenances` is the layer
/// stack the composition must produce, and `expected_excited` the merged
/// boolean. The case name records which rung is expected to win.
struct CliLayerCase {
    cli_args: &'static [&'static str],
    expected_provenances: &'static [MergeProvenance],
    expected_excited: bool,
}

/// An explicit CLI value that happens to equal the struct default must still
/// produce a CLI layer, while an absent argument must not.
///
/// The generated guard used to compare the whole sanitized CLI object against
/// the whole defaults object and skip `composer.push_cli` when they matched.
/// Restating a default on the command line therefore discarded the entire CLI
/// layer, and a lower-precedence environment value silently won. The layer
/// stack is asserted directly so the regression is named at its source rather
/// than surfacing as a distant merge mismatch, and the absent row pins the
/// contrapositive: the fix must not make the CLI layer unconditional.
#[rstest]
#[case::explicit_false(CliLayerCase {
    cli_args: &["prog", "--excited=false"],
    expected_provenances: &[
        MergeProvenance::Defaults,
        MergeProvenance::Environment,
        MergeProvenance::Cli,
    ],
    expected_excited: false,
})]
#[case::absent(CliLayerCase {
    cli_args: &["prog"],
    expected_provenances: &[MergeProvenance::Defaults, MergeProvenance::Environment],
    expected_excited: true,
})]
fn compose_layers_tracks_cli_layer_presence(#[case] case: CliLayerCase) -> Result<()> {
    // One hermetic source backs both layers: the working directory and the XDG
    // bases are pinned to an empty root, so nothing on the host or in the
    // process's directory can reach the composition.
    let root = tempfile::tempdir().context("create the empty root")?;
    let env = Arc::new(hermetic(
        MapEnv::new().with_var("APP_EXCITED", "true"),
        root.path(),
    ));

    let composition =
        SingleFieldConfig::compose_layers_from_iter_with_env(case.cli_args.iter().copied(), env);
    let (layers, errors) = composition.into_parts();

    ensure!(errors.is_empty(), "expected composition without errors");
    let provenances: Vec<MergeProvenance> = layers.iter().map(MergeLayer::provenance).collect();
    ensure!(
        provenances == case.expected_provenances,
        "unexpected provenance stack: {provenances:?}"
    );

    let merged = SingleFieldConfig::merge_from_layers(layers)
        .map_err(|err| anyhow::anyhow!(err))
        .context("merge the composed layers")?;
    ensure!(
        merged.excited == case.expected_excited,
        "expected excited {}, got {}",
        case.expected_excited,
        merged.excited
    );
    Ok(())
}
