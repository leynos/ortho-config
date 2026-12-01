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
/// binary does not accept; `cli_short = false` is how that handwritten parser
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

/// What one long-only case expects from the parser.
enum LongOnlyOutcome {
    /// The long flag parsed and produced this endpoint.
    Endpoint(Option<&'static str>),
    /// The parser rejected the invocation.
    Rejected,
}

/// The long flag is the only spelling the parser carries.
#[rstest]
#[case::long_accepted(
    &["prog", "--endpoint", "db.example"],
    LongOnlyOutcome::Endpoint(Some("db.example"))
)]
#[case::absent(&["prog"], LongOnlyOutcome::Endpoint(None))]
#[case::withheld_short(
    &["prog", "-e", "db.example"],
    LongOnlyOutcome::Rejected
)]
fn a_long_only_field_exposes_only_its_long_flag(
    #[case] args: &[&str],
    #[case] outcome: LongOnlyOutcome,
) -> Result<()> {
    match outcome {
        LongOnlyOutcome::Endpoint(expected) => {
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
        LongOnlyOutcome::Rejected => reject::<LongOnlyConfig>(args, "the derived short flag"),
    }
}

/// What one short-only case expects from the parser.
enum QuietOutcome {
    /// The short flag parsed and produced this value.
    Quiet(Option<bool>),
    /// The parser rejected the invocation.
    Rejected,
}

/// The short flag is the only spelling the parser carries, including when it
/// clears a lower layer.
#[rstest]
#[case::short_accepted(&[], &[], &["prog", "-q"], QuietOutcome::Quiet(Some(true)))]
#[case::explicit_false(&[], &[], &["prog", "-q=false"], QuietOutcome::Quiet(Some(false)))]
#[case::absent(&[], &[], &["prog"], QuietOutcome::Quiet(None))]
#[case::withheld_long(&[], &[], &["prog", "--quiet=false"], QuietOutcome::Rejected)]
#[case::clears_lower_layer_true(
    &[(".short_only.toml", "quiet = true\n")],
    &[("SHORTONLY_CONFIG_PATH", ".short_only.toml"), ("SHORTONLY_QUIET", "true")],
    &["prog", "-q=false"],
    QuietOutcome::Quiet(Some(false))
)]
#[case::omission_preserves_lower_layers(
    &[(".short_only.toml", "quiet = true\n")],
    &[("SHORTONLY_CONFIG_PATH", ".short_only.toml"), ("SHORTONLY_QUIET", "true")],
    &["prog"],
    QuietOutcome::Quiet(Some(true))
)]
fn a_short_only_boolean_field_exposes_only_its_short_flag(
    #[case] files: &[(&str, &str)],
    #[case] env: &[(&str, &str)],
    #[case] args: &[&str],
    #[case] outcome: QuietOutcome,
) -> Result<()> {
    match outcome {
        QuietOutcome::Quiet(expected) => {
            run_config_case(files, env, args, |config: &ShortOnlyConfig| {
                ensure!(
                    config.quiet == expected,
                    "expected quiet {expected:?}, got {:?}",
                    config.quiet
                );
                Ok(())
            })
            .map(|_| ())
        }
        QuietOutcome::Rejected => reject::<ShortOnlyConfig>(args, "the derived long flag"),
    }
}

/// What one configuration-only case expects from the parser.
enum ConfigOnlyOutcome {
    /// The field loaded from a file or the environment.
    Workers(&'static [&'static str]),
    /// The parser rejected the invocation.
    Rejected,
}

/// A both-disabled field keeps its other sources and gains no flag.
#[rstest]
#[case::from_file(
    &[(".nospelling.toml", "workers = [\"queue-a\"]\n")],
    &[("NOSPELLING_CONFIG_PATH", ".nospelling.toml")],
    &["prog"],
    ConfigOnlyOutcome::Workers(&["queue-a"])
)]
#[case::from_environment(
    &[],
    &[("NOSPELLING_WORKERS", "queue-b")],
    &["prog"],
    ConfigOnlyOutcome::Workers(&["queue-b"])
)]
#[case::withheld_long(
    &[],
    &[],
    &["prog", "--workers", "queue-a"],
    ConfigOnlyOutcome::Rejected
)]
#[case::withheld_short(
    &[],
    &[],
    &["prog", "-w", "queue-a"],
    ConfigOnlyOutcome::Rejected
)]
fn a_both_disabled_field_loads_only_from_other_sources(
    #[case] files: &[(&str, &str)],
    #[case] env: &[(&str, &str)],
    #[case] args: &[&str],
    #[case] outcome: ConfigOnlyOutcome,
) -> Result<()> {
    match outcome {
        ConfigOnlyOutcome::Workers(expected) => {
            run_config_case(files, env, args, |config: &NoSpellingConfig| {
                let wanted: Vec<String> = expected.iter().map(|item| String::from(*item)).collect();
                ensure!(
                    config.workers == wanted,
                    "a configuration-only field must load from the other sources, got {:?}",
                    config.workers
                );
                Ok(())
            })
            .map(|_| ())
        }
        ConfigOnlyOutcome::Rejected => reject::<NoSpellingConfig>(args, "a disabled spelling"),
    }
}

/// Asserts the parser rejects `args`, naming the spelling under test.
///
/// The parse is driven without fixtures: a rejection must happen before any
/// source is consulted, so an accepted flag would parse successfully and fail
/// this assertion.
fn reject<T>(args: &[&str], spelling: &str) -> Result<()>
where
    T: OrthoConfig,
{
    let result = T::load_from_iter(args.iter().copied()).to_anyhow();
    ensure!(
        result.is_err(),
        "{spelling} must be rejected, but the parser accepted it"
    );
    Ok(())
}

/// A configuration-only field that also opts into default-as-absent loading.
///
/// The field has no generated argument, so the loader must not ask clap for a
/// value source it never registered. The file value has to survive the load
/// intact.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "DEFAULTABSENT_")]
struct ConfigOnlyDefaultAsAbsent {
    #[ortho_config(
        cli_long = false,
        cli_short = false,
        cli_default_as_absent,
        default = 7
    )]
    retries: u32,
}

#[test]
fn a_configuration_only_field_with_default_as_absent_loads() -> Result<()> {
    run_config_case(
        &[(".default_absent.toml", "retries = 9\n")],
        &[("DEFAULTABSENT_CONFIG_PATH", ".default_absent.toml")],
        &["prog"],
        |config: &ConfigOnlyDefaultAsAbsent| {
            ensure!(
                config.retries == 9,
                "the file value must survive the load, got {}",
                config.retries
            );
            Ok(())
        },
    )
    .map(|_| ())
}
