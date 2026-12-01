//! Behavioural contracts for `CsvEnv` per-field value parsers.
//!
//! Every case composes the provider by hand, injects a fresh [`MapEnv`], and
//! observes the result through [`Figment::extract`]. That proves the parser
//! receives the raw value, replaces CSV and scalar parsing for its own path
//! only, and reports failures against the offending key.

use anyhow::{Context, Result, anyhow, ensure};
use figment::{
    Figment,
    error::{Actual, Error, Kind},
    value::Value,
};
use ortho_config::{CsvEnv, MapEnv};
use rstest::rstest;
use serde::Deserialize;
use std::sync::Arc;

#[path = "csv_env_value_parser/case_sensitivity.rs"]
mod case_insensitive;

/// Acceptance settings: one field opts into the strict Boolean spelling, and
/// one keeps numeric parsing.
#[derive(Debug, Deserialize)]
struct Settings {
    flag: bool,
    jobs: usize,
}

/// Accept `true`, `false`, `1`, and `0` exactly as written.
///
/// Surrounding whitespace and other spellings such as `True` are rejected, so
/// a test can distinguish the raw value from the default trimmed one.
fn strict_bool(raw: &str) -> Result<Value, Error> {
    match raw {
        "true" | "1" => Ok(true.into()),
        "false" | "0" => Ok(false.into()),
        other => Err(Kind::InvalidValue(
            Actual::Str(other.to_owned()),
            String::from("one of `true`, `false`, `1`, or `0`"),
        )
        .into()),
    }
}

/// Build a raw provider with `strict_bool` registered for `flag`.
fn settings_provider(vars: &[(&str, &str)]) -> CsvEnv {
    let source = vars.iter().fold(MapEnv::new(), |env, (key, value)| {
        env.with_var(*key, *value)
    });
    CsvEnv::raw()
        .with_source(Arc::new(source))
        .value_parser("flag", strict_bool)
}

/// Extract [`Settings`] from `provider`.
fn extract_settings(provider: CsvEnv) -> Result<Settings, Error> {
    Figment::new().merge(provider).extract()
}

/// Settings with only the Boolean field, for cases without an integer sibling.
#[derive(Debug, Deserialize)]
struct FlagOnly {
    flag: bool,
}

/// Assert extraction failed and return the reported error path.
fn failed_path(vars: &[(&str, &str)]) -> Result<Vec<String>> {
    match extract_settings(settings_provider(vars)) {
        Ok(settings) => Err(anyhow!(
            "expected extraction failure, but flag={} and jobs={}",
            settings.flag,
            settings.jobs
        )),
        Err(error) => Ok(error.path),
    }
}

/// The acceptance criterion: `flag: bool` accepts `1` and `0` through the
/// registered parser while `jobs: usize` still deserializes an integer.
#[rstest]
#[case("1", true, "1", 1_usize)]
#[case("0", false, "7", 7_usize)]
fn registered_parser_accepts_boolean_digits(
    #[case] flag: &str,
    #[case] expected_flag: bool,
    #[case] jobs: &str,
    #[case] expected_jobs: usize,
) -> Result<()> {
    let settings = extract_settings(settings_provider(&[("FLAG", flag), ("JOBS", jobs)]))
        .context("registered Boolean digits and an integer sibling must extract")?;

    ensure!(
        settings.flag == expected_flag,
        "expected flag={expected_flag}, got {}",
        settings.flag
    );
    ensure!(
        settings.jobs == expected_jobs,
        "expected jobs={expected_jobs}, got {}",
        settings.jobs
    );
    Ok(())
}

/// A strict parser rejects `True`; the failure names the offending key and
/// keeps the parser's own error kind.
#[test]
fn strict_parser_rejects_mixed_case_and_names_the_key() -> Result<()> {
    let error = extract_settings(settings_provider(&[("FLAG", "True"), ("JOBS", "1")]))
        .err()
        .ok_or_else(|| anyhow!("a strict Boolean parser must reject `True`"))?;

    ensure!(
        error.path == vec![String::from("flag")],
        "the error must name `flag`, got {:?}",
        error.path
    );
    ensure!(
        matches!(&error.kind, Kind::InvalidValue(Actual::Str(raw), _) if raw == "True"),
        "the parser's own invalid-value kind must survive, got {:?}",
        error.kind
    );
    Ok(())
}

/// The parser sees the raw value, so surrounding whitespace is rejected even
/// though the default scalar rule would trim it.
#[test]
fn strict_parser_rejects_surrounding_whitespace() -> Result<()> {
    let path = failed_path(&[("FLAG", " 1"), ("JOBS", "1")])?;

    ensure!(
        path.ends_with(&[String::from("flag")]),
        "the error path must end in `flag`, got {path:?}"
    );
    Ok(())
}

/// A path with no registration still trims and accepts case-insensitive
/// `true`/`false`, proving the default rule was not replaced wholesale.
#[rstest]
#[case("  TRUE  ", true)]
#[case("False", false)]
fn unregistered_boolean_keeps_the_default_rule(
    #[case] raw: &str,
    #[case] expected: bool,
) -> Result<()> {
    #[derive(Debug, Deserialize)]
    struct DefaultBoolean {
        other: bool,
    }

    let source = Arc::new(MapEnv::new().with_var("OTHER", raw));
    let provider = CsvEnv::raw()
        .with_source(source)
        .value_parser("flag", strict_bool);
    let settings: DefaultBoolean = Figment::new()
        .merge(provider)
        .extract()
        .context("an unregistered Boolean must keep the default scalar rule")?;

    ensure!(
        settings.other == expected,
        "expected other={expected}, got {}",
        settings.other
    );
    Ok(())
}

/// Nested paths are matched after the prefix and split transforms, and the
/// reported failure names every component.
#[test]
fn nested_registration_matches_the_transformed_path() -> Result<()> {
    #[derive(Debug, Deserialize)]
    struct Nested {
        database: Database,
    }

    #[derive(Debug, Deserialize)]
    struct Database {
        enabled: bool,
        port: u16,
    }

    let source = Arc::new(
        MapEnv::new()
            .with_var("APP_DATABASE__ENABLED", "0")
            .with_var("APP_DATABASE__PORT", "5432"),
    );
    let provider = CsvEnv::prefixed("APP_")
        .split("__")
        .with_source(source)
        .value_parser("database.enabled", strict_bool);
    let nested: Nested = Figment::new()
        .merge(provider)
        .extract()
        .context("the nested registered path must extract alongside its sibling")?;

    ensure!(
        !nested.database.enabled,
        "the registered parser must convert `0` to false"
    );
    ensure!(
        nested.database.port == 5432,
        "the unregistered integer sibling must keep numeric parsing, got {}",
        nested.database.port
    );
    Ok(())
}

/// A nested parser failure reports both key components in order.
#[test]
fn nested_parser_failure_reports_the_full_path() -> Result<()> {
    /// The failure path is the contract, so neither field is read.
    #[derive(Debug, Deserialize)]
    struct Nested {
        #[expect(dead_code, reason = "the test only inspects the error path")]
        database: Database,
    }

    /// The failure path is the contract, so this leaf is never read.
    #[derive(Debug, Deserialize)]
    struct Database {
        #[expect(dead_code, reason = "the test only inspects the error path")]
        enabled: bool,
    }

    let source = Arc::new(MapEnv::new().with_var("APP_DATABASE__ENABLED", "maybe"));
    let provider = CsvEnv::prefixed("APP_")
        .split("__")
        .with_source(source)
        .value_parser("database.enabled", strict_bool);

    let error = Figment::new()
        .merge(provider)
        .extract::<Nested>()
        .err()
        .ok_or_else(|| anyhow!("the strict parser must reject `maybe`"))?;

    ensure!(
        error.path == vec![String::from("database"), String::from("enabled")],
        "the error must name the full path, got {:?}",
        error.path
    );
    Ok(())
}

/// A registered parser replaces CSV splitting for its path and receives the
/// whole comma-containing value.
#[rstest]
#[case(true)]
#[case(false)]
fn registered_parser_owns_the_whole_value(#[case] csv: bool) -> Result<()> {
    #[derive(Debug, Deserialize)]
    struct Values {
        values: String,
    }

    let source = Arc::new(MapEnv::new().with_var("VALUES", "one, two"));
    let provider = CsvEnv::raw()
        .csv(csv)
        .with_source(source)
        .value_parser("values", |raw: &str| Ok(Value::from(raw.to_owned())));
    let values: Values = Figment::new()
        .merge(provider)
        .extract()
        .context("a registered parser must own its value regardless of CSV mode")?;

    ensure!(
        values.values == "one, two",
        "expected the untrimmed whole value, got {:?}",
        values.values
    );
    Ok(())
}

/// A later registration for the same path replaces the earlier parser.
#[test]
fn a_later_registration_replaces_the_earlier_parser() -> Result<()> {
    let source = Arc::new(MapEnv::new().with_var("FLAG", "enabled"));
    let provider = CsvEnv::raw()
        .with_source(source)
        .value_parser("flag", |_: &str| {
            Err(Error::from("the first registration must not run"))
        })
        .value_parser("flag", |raw: &str| Ok(Value::from(raw == "enabled")));
    let settings: FlagOnly = Figment::new()
        .merge(provider)
        .extract()
        .context("the replacement parser must accept `enabled`")?;

    ensure!(
        settings.flag,
        "the later registration must replace the earlier parser"
    );
    Ok(())
}

/// A cloned provider keeps the parsers registered before the clone.
#[test]
fn a_cloned_provider_keeps_its_parsers() -> Result<()> {
    let source = Arc::new(MapEnv::new().with_var("FLAG", "1"));
    let provider = CsvEnv::raw()
        .with_source(source)
        .value_parser("flag", strict_bool);
    let cloned = provider.clone();
    let settings: FlagOnly = Figment::new()
        .merge(cloned)
        .extract()
        .context("a cloned provider must keep its registered parsers")?;

    ensure!(
        settings.flag,
        "the clone must still parse `1` with the registered parser"
    );
    Ok(())
}
