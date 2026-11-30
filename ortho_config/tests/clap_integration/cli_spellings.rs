//! Integration tests for the `cli_long` and `cli_short` spelling opt-outs.
//!
//! Each case drives the generated parser through the public API, so the
//! assertion is about the flags the binary actually accepts rather than about
//! the metadata the derive believes it emitted. A withheld spelling must be
//! rejected, and disabling both spellings must behave exactly like
//! `skip_cli`: the field loads from files and the environment, and the parser
//! carries no flag for it.

use super::common::{OrthoConfig, ToAnyhow, run_config_case};
use anyhow::{Result, ensure};
use rstest::rstest;
use serde::{Deserialize, Serialize};

/// A configuration whose `endpoint` field documents only its long flag.
///
/// `endpoint` would derive `-e`, which the real parser of the downstream
/// binary does not accept; `cli_short = false` is how that hand-written parser
/// is described without inventing a flag.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "LONGONLY_")]
struct LongOnlyConfig {
    #[ortho_config(cli_short = false)]
    endpoint: Option<String>,
}

/// A configuration whose `quiet` field documents only its short flag.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "SHORTONLY_")]
struct ShortOnlyConfig {
    #[ortho_config(cli_long = false)]
    quiet: Option<bool>,
}

/// A configuration with a field the CLI does not carry at all.
///
/// Both spellings disabled normalizes into the `skip_cli` path, so `workers`
/// keeps its environment and file metadata and gains no flag.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "NOSPELLING_")]
struct NoSpellingConfig {
    #[ortho_config(cli_long = false, cli_short = false, default = Vec::new())]
    workers: Vec<String>,
    #[ortho_config(default = 1)]
    value: u32,
}

#[rstest]
#[case::long_accepted(&["prog", "--endpoint", "db.example"], Some("db.example"))]
#[case::absent(&["prog"], None)]
fn a_long_only_field_accepts_its_long_flag(
    #[case] args: &[&str],
    #[case] expected: Option<&str>,
) -> Result<()> {
    run_config_case(&[], &[], args, |config: &LongOnlyConfig| {
        ensure!(
            config.endpoint.as_deref() == expected,
            "expected endpoint {expected:?}, got {:?}",
            config.endpoint
        );
        Ok(())
    })
    .map(|_| ())
}

#[test]
fn a_long_only_field_rejects_its_withheld_short_flag() -> Result<()> {
    let result = LongOnlyConfig::load_from_iter(["prog", "-e", "db.example"].into_iter())
        .to_anyhow()
        .map(|config| config.endpoint);
    ensure!(
        result.is_err(),
        "the derived short flag must be rejected once it is disabled, got {result:?}"
    );
    Ok(())
}

#[rstest]
#[case::short_accepted(&["prog", "-q"], Some(true))]
#[case::explicit_false(&["prog", "-q=false"], Some(false))]
#[case::absent(&["prog"], None)]
fn a_short_only_boolean_field_accepts_its_short_flag(
    #[case] args: &[&str],
    #[case] expected: Option<bool>,
) -> Result<()> {
    run_config_case(&[], &[], args, |config: &ShortOnlyConfig| {
        ensure!(
            config.quiet == expected,
            "expected quiet {expected:?}, got {:?}",
            config.quiet
        );
        Ok(())
    })
    .map(|_| ())
}

#[test]
fn a_short_only_field_rejects_its_withheld_long_flag() -> Result<()> {
    let result = ShortOnlyConfig::load_from_iter(["prog", "--quiet=false"].into_iter())
        .to_anyhow()
        .map(|config| config.quiet);
    ensure!(
        result.is_err(),
        "the derived long flag must be rejected once it is disabled, got {result:?}"
    );
    Ok(())
}

#[test]
fn a_short_only_boolean_clears_a_lower_layer_true() -> Result<()> {
    run_config_case(
        &[(".longonly_short.toml", "quiet = true\n")],
        &[
            ("SHORTONLY_CONFIG_PATH", ".longonly_short.toml"),
            ("SHORTONLY_QUIET", "true"),
        ],
        &["prog", "-q=false"],
        |config: &ShortOnlyConfig| {
            ensure!(
                config.quiet == Some(false),
                "an explicit short false must clear a file and environment true, got {:?}",
                config.quiet
            );
            Ok(())
        },
    )
    .map(|_| ())
}

#[test]
fn a_short_only_boolean_omission_preserves_lower_layers() -> Result<()> {
    run_config_case(
        &[(".longonly_short.toml", "quiet = true\n")],
        &[
            ("SHORTONLY_CONFIG_PATH", ".longonly_short.toml"),
            ("SHORTONLY_QUIET", "true"),
        ],
        &["prog"],
        |config: &ShortOnlyConfig| {
            ensure!(
                config.quiet == Some(true),
                "omitting the flag must preserve the lower-layer true, got {:?}",
                config.quiet
            );
            Ok(())
        },
    )
    .map(|_| ())
}

#[test]
fn a_both_disabled_field_loads_from_a_file() -> Result<()> {
    run_config_case(
        &[(".nospelling_both.toml", "workers = [\"queue-a\"]\n")],
        &[("NOSPELLING_CONFIG_PATH", ".nospelling_both.toml")],
        &["prog"],
        |config: &NoSpellingConfig| {
            ensure!(
                config.workers == vec![String::from("queue-a")],
                "a configuration-only field must still load from a file, got {:?}",
                config.workers
            );
            Ok(())
        },
    )
    .map(|_| ())
}

#[test]
fn a_both_disabled_field_loads_from_the_environment() -> Result<()> {
    run_config_case(
        &[],
        &[("NOSPELLING_WORKERS", "queue-b")],
        &["prog"],
        |config: &NoSpellingConfig| {
            ensure!(
                config.workers == vec![String::from("queue-b")],
                "a configuration-only field must still load from the environment, got {:?}",
                config.workers
            );
            Ok(())
        },
    )
    .map(|_| ())
}

#[rstest]
#[case::withheld_long(&["prog", "--workers", "queue-a"])]
#[case::withheld_short(&["prog", "-w", "queue-a"])]
fn a_both_disabled_field_accepts_no_flag(#[case] args: &[&str]) -> Result<()> {
    let result = NoSpellingConfig::load_from_iter(args.iter().copied())
        .to_anyhow()
        .map(|config| config.workers);
    ensure!(
        result.is_err(),
        "a field with both spellings disabled must not be reachable from the CLI, got {result:?}"
    );
    Ok(())
}
