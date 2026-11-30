//! Property coverage for the sparse CLI layer's membership rule.
//!
//! The generated compose body copies a field into the CLI layer exactly when
//! clap attributes an explicit source to it. The example suite in
//! `cli_explicit_equals_default.rs` pins one hand-picked combination per field
//! shape; this suite generates every combination of typed and omitted fields so
//! a rule that accidentally keyed on the parsed value, or that copied an
//! omitted field, cannot hide behind those examples.
//!
//! Each generated case writes a file that restates every configured default and
//! an environment that disagrees with all of them. An omitted field therefore
//! takes the environment value, while a typed field keeps the default it
//! restates, so the merged values are independent evidence for which fields
//! entered the layer.

use anyhow::{Context as _, Result, anyhow, ensure};
use camino::{Utf8Path, Utf8PathBuf};
use cap_std::{ambient_authority, fs_utf8::Dir};
use ortho_config::{
    EnvSource, MapEnv, MergeLayer, MergeProvenance, OrthoConfig, OrthoResult, ScanEnvSource,
};
use proptest::prelude::*;
use proptest::test_runner::{Config, TestCaseError, TestRunner};
use rstest::rstest;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[path = "support/hermetic_env.rs"]
mod hermetic_env;

use hermetic_env::hermetic;

/// The number of generated typed-flag vectors per compose path.
///
/// Each case writes and reads a small file, so this is bounded to keep the
/// suite cheap while still reaching every combination worth exercising.
const CASES: u32 = 16;

/// Declarative configuration carrying one field of each relevant shape.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "EQD_")]
struct DeclarativeDefaults {
    /// Scalar whose configured default a typed flag restates.
    #[ortho_config(default = 443)]
    port: u16,
    /// Boolean whose configured default a typed flag restates.
    #[ortho_config(default = false)]
    verbose: bool,
    /// Optional value whose configured default a typed flag restates.
    #[ortho_config(default = String::from("info"))]
    label: Option<String>,
    /// Collection replaced wholesale by a typed value.
    #[ortho_config(default = vec![String::from("alpha")], merge_strategy = "replace")]
    tags: Vec<String>,
}

/// Profile-enabled configuration with the same field shapes.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "EQP_", profiles)]
struct ProfiledDefaults {
    /// Scalar whose configured default a typed flag restates.
    #[ortho_config(default = 443)]
    port: u16,
    /// Boolean whose configured default a typed flag restates.
    #[ortho_config(default = false)]
    verbose: bool,
    /// Optional value whose configured default a typed flag restates.
    #[ortho_config(default = String::from("info"))]
    label: Option<String>,
    /// Collection replaced wholesale by a typed value.
    #[ortho_config(default = vec![String::from("alpha")], merge_strategy = "replace")]
    tags: Vec<String>,
}

/// Which generated compose path a case exercises.
#[derive(Clone, Copy, Debug)]
enum FixturePath {
    /// The compatibility path without profile support.
    Declarative,
    /// The profile-enabled path, which previously compared whole objects.
    Profiled,
}

/// A configuration type this suite can compose and inspect.
trait CaseConfig: OrthoConfig {
    /// Prefix shared by the fixture's environment variables.
    const PREFIX: &'static str;

    /// Compose the layers through the injected-environment entry point.
    fn compose<I, T, E>(iter: I, env: Arc<E>) -> ortho_config::declarative::LayerComposition
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
        E: EnvSource + ScanEnvSource + 'static;

    /// Merge the composed layers through the generated implementation.
    fn merge(layers: Vec<MergeLayer<'static>>) -> OrthoResult<Self>;

    /// The observed field values.
    fn observed(&self) -> Observed<'_>;
}

/// Values observed in a merged fixture.
struct Observed<'a> {
    /// Observed scalar value.
    port: u16,
    /// Observed boolean value.
    verbose: bool,
    /// Observed optional value.
    label: Option<&'a str>,
    /// Observed collection value.
    tags: &'a [String],
}

impl CaseConfig for DeclarativeDefaults {
    const PREFIX: &'static str = "EQD_";

    fn compose<I, T, E>(iter: I, env: Arc<E>) -> ortho_config::declarative::LayerComposition
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
        E: EnvSource + ScanEnvSource + 'static,
    {
        Self::compose_layers_from_iter_with_env(iter, env)
    }

    fn merge(layers: Vec<MergeLayer<'static>>) -> OrthoResult<Self> {
        Self::merge_from_layers(layers)
    }

    fn observed(&self) -> Observed<'_> {
        Observed {
            port: self.port,
            verbose: self.verbose,
            label: self.label.as_deref(),
            tags: &self.tags,
        }
    }
}

impl CaseConfig for ProfiledDefaults {
    const PREFIX: &'static str = "EQP_";

    fn compose<I, T, E>(iter: I, env: Arc<E>) -> ortho_config::declarative::LayerComposition
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
        E: EnvSource + ScanEnvSource + 'static,
    {
        Self::compose_layers_from_iter_with_env(iter, env)
    }

    fn merge(layers: Vec<MergeLayer<'static>>) -> OrthoResult<Self> {
        Self::merge_from_layers(layers)
    }

    fn observed(&self) -> Observed<'_> {
        Observed {
            port: self.port,
            verbose: self.verbose,
            label: self.label.as_deref(),
            tags: &self.tags,
        }
    }
}

/// The file every generated case writes: all four configured defaults.
const FILE_BODY: &str = "port = 443\nverbose = false\nlabel = \"info\"\ntags = [\"alpha\"]\n";

/// The environment every generated case sets, disagreeing with each default.
const ENVIRONMENT: [(&str, &str); 4] = [
    ("PORT", "8443"),
    ("VERBOSE", "true"),
    ("LABEL", "debug"),
    ("TAGS", "[\"env\"]"),
];

/// The values a generated case must merge to.
#[derive(Clone, Copy, Debug)]
struct Expected {
    /// Expected scalar value.
    port: u16,
    /// Expected boolean value.
    verbose: bool,
    /// Expected optional value.
    label: &'static str,
    /// Expected collection value.
    tags: &'static [&'static str],
}

/// The CLI layer appears exactly when some field was typed on the command line.
#[rstest]
fn cli_layer_presence_follows_typed_arguments(
    #[values(FixturePath::Declarative, FixturePath::Profiled)] path: FixturePath,
) -> Result<()> {
    // Field order: port, verbose, label, tags.
    let strategy = proptest::collection::vec(any::<bool>(), 4);
    let config = Config {
        cases: CASES,
        ..Config::default()
    };
    let mut runner = TestRunner::new(config);
    runner
        .run(&strategy, |typed: Vec<bool>| {
            run_generated_case(path, &typed.into())
                .map_err(|err| TestCaseError::fail(err.to_string()))
        })
        .map_err(|err| anyhow!("the membership property failed: {err}"))?;
    Ok(())
}

/// Compose one generated typed-flag vector and assert membership and values.
fn run_generated_case(path: FixturePath, typed: &TypedFields) -> Result<()> {
    let dir = tempfile::tempdir().context("create the fixture directory")?;
    let root = Utf8Path::from_path(dir.path())
        .ok_or_else(|| anyhow!("temporary fixture path is not UTF-8"))?
        .to_owned();
    let config_path = write_config(&root)?;
    let case = generated_case(typed);
    match path {
        FixturePath::Declarative => {
            let env = generated_environment::<DeclarativeDefaults>(&root, &config_path);
            compose_and_check::<DeclarativeDefaults, _>(&case, env)
        }
        FixturePath::Profiled => {
            let env = generated_environment::<ProfiledDefaults>(&root, &config_path);
            compose_and_check::<ProfiledDefaults, _>(&case, env)
        }
    }
}

/// Write `FILE_BODY` to `app.toml` beneath `root`, returning its UTF-8 path.
fn write_config(root: &Utf8Path) -> Result<Utf8PathBuf> {
    let cap = Dir::open_ambient_dir(root, ambient_authority()).context("open fixture dir")?;
    cap.write("app.toml", FILE_BODY.as_bytes())
        .context("write app.toml")?;
    Ok(root.join("app.toml"))
}

/// The case a generated typed-flag vector describes.
struct GeneratedCase {
    /// Command-line arguments, including the program name.
    arguments: Vec<String>,
    /// Values the merged configuration must hold.
    expected: Expected,
    /// Whether the composition must include a CLI layer.
    expect_cli_layer: bool,
}

/// The fields a generated case may type, in declaration order.
const FIELDS: [Field; 4] = [Field::Port, Field::Verbose, Field::Label, Field::Tags];

/// One configuration field a generated case decides whether to type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Field {
    /// The scalar field.
    Port,
    /// The boolean field.
    Verbose,
    /// The optional field.
    Label,
    /// The collection field.
    Tags,
}

/// The fields a generated case typed on the command line.
struct TypedFields(std::collections::BTreeSet<Field>);

impl From<Vec<bool>> for TypedFields {
    fn from(flags: Vec<bool>) -> Self {
        let typed = FIELDS
            .into_iter()
            .zip(flags)
            .filter_map(|(field, is_typed)| is_typed.then_some(field))
            .collect();
        Self(typed)
    }
}

impl TypedFields {
    /// Whether `field` was typed.
    fn contains(&self, field: Field) -> bool {
        self.0.contains(&field)
    }

    /// Whether any field was typed.
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Turn typed-field choices into a case with its expected outcome.
fn generated_case(typed: &TypedFields) -> GeneratedCase {
    let mut arguments = vec![String::from("prog")];
    for (field, values) in [
        (Field::Port, ["--port", "443"]),
        (Field::Verbose, ["--verbose", ""]),
        (Field::Label, ["--label", "info"]),
        (Field::Tags, ["--tags", "alpha"]),
    ] {
        if !typed.contains(field) {
            continue;
        }
        arguments.push(String::from(values[0]));
        if !values[1].is_empty() {
            arguments.push(String::from(values[1]));
        }
    }
    // A typed `--verbose` and the environment value both yield `true`, so the
    // boolean cannot discriminate; layer membership is its evidence.
    let expected = Expected {
        port: if typed.contains(Field::Port) {
            443
        } else {
            8443
        },
        verbose: true,
        label: if typed.contains(Field::Label) {
            "info"
        } else {
            "debug"
        },
        tags: if typed.contains(Field::Tags) {
            &["alpha"]
        } else {
            &["env"]
        },
    };
    GeneratedCase {
        arguments,
        expected,
        expect_cli_layer: !typed.is_empty(),
    }
}

/// Build the environment that disagrees with every configured default.
fn generated_environment<T: CaseConfig>(
    root: &Utf8Path,
    config_path: &Utf8Path,
) -> impl EnvSource + ScanEnvSource + 'static {
    let mut environment = MapEnv::new()
        .with_var("HOME", root.join("home-empty").as_std_path())
        .with_var(
            format!("{}CONFIG_PATH", T::PREFIX),
            config_path.as_std_path(),
        );
    for (key, value) in ENVIRONMENT {
        environment.insert(format!("{}{key}", T::PREFIX), value);
    }
    hermetic(environment, root.as_std_path())
}

/// Compose a generated case, assert its layer membership, and merge it.
fn compose_and_check<T, E>(case: &GeneratedCase, env: E) -> Result<()>
where
    T: CaseConfig,
    E: EnvSource + ScanEnvSource + 'static,
{
    let composition = T::compose(case.arguments.iter().map(String::as_str), Arc::new(env));
    let (layers, errors) = composition.into_parts();
    ensure!(errors.is_empty(), "composition errors: {errors:?}");

    let has_cli_layer = layers
        .iter()
        .any(|layer| layer.provenance() == MergeProvenance::Cli);
    ensure!(
        has_cli_layer == case.expect_cli_layer,
        "expected CLI layer present = {}, got layer stack {:?}",
        case.expect_cli_layer,
        layer_provenances(&layers)
    );

    let merged = T::merge(layers)
        .map_err(|err| anyhow!(err))
        .context("merge the composed layers")?;
    assert_values(&merged, &case.expected)
}

/// Compare every merged field with `expected`, naming the first mismatch.
fn assert_values<T: CaseConfig>(config: &T, expected: &Expected) -> Result<()> {
    let actual = config.observed();
    ensure!(
        actual.port == expected.port,
        "expected port {}, got {}",
        expected.port,
        actual.port
    );
    ensure!(
        actual.verbose == expected.verbose,
        "expected verbose {}, got {}",
        expected.verbose,
        actual.verbose
    );
    ensure!(
        actual.label == Some(expected.label),
        "expected label {:?}, got {:?}",
        expected.label,
        actual.label
    );
    let actual_tags: Vec<&str> = actual.tags.iter().map(String::as_str).collect();
    ensure!(
        actual_tags == expected.tags,
        "expected tags {:?}, got {:?}",
        expected.tags,
        actual_tags
    );
    Ok(())
}

/// The provenance labels of a layer stack, for failure diagnostics.
fn layer_provenances(layers: &[MergeLayer<'static>]) -> Vec<MergeProvenance> {
    layers.iter().map(MergeLayer::provenance).collect()
}
