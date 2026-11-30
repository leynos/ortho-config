//! Key-matching contracts for `CsvEnv` per-field value parsers.
//!
//! A registered path is matched independently of the provider's key casing, so
//! a lower-case registration still applies when `lowercase(false)` preserves
//! an upper-case key. Whitespace inside an emitted component is significant,
//! so a parser cannot fire for a path the caller never registered.

use anyhow::{Context, Result, ensure};
use figment::{
    Figment,
    error::{Actual, Error, Kind},
    value::Value,
};
use ortho_config::{CsvEnv, MapEnv};
use serde::Deserialize;
use std::sync::Arc;

/// Accept `true`, `false`, `1`, and `0` exactly as written.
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

/// Registration is case-insensitive even when the provider keeps key casing.
#[test]
fn registration_is_case_insensitive_with_lowercase_disabled() -> Result<()> {
    /// Deserialization key matching the provider's preserved upper-case key.
    #[derive(Debug, Deserialize)]
    struct UpperFlag {
        #[serde(rename = "FLAG")]
        flag: bool,
    }

    let source = Arc::new(MapEnv::new().with_var("FLAG", "1"));
    let provider = CsvEnv::raw()
        .lowercase(false)
        .with_source(source)
        .value_parser("flag", strict_bool);
    let settings: UpperFlag = Figment::new()
        .merge(provider)
        .extract()
        .context("a lower-case registration must match an upper-case key")?;

    ensure!(
        settings.flag,
        "the case-insensitive registration must accept `1`"
    );
    Ok(())
}

/// Whitespace inside an emitted component makes a distinct path, so a strict
/// parser registered for `database.enabled` must not reject its sibling.
///
/// The spaced key carries `True`, which the default rule accepts and the strict
/// parser rejects, so a lookup that trimmed the component would fail the load.
#[test]
fn internal_component_whitespace_is_a_distinct_path() -> Result<()> {
    /// Configuration matching both the exact and the whitespace-bearing key.
    #[derive(Debug, Deserialize)]
    struct Emitted {
        database: Database,
    }

    /// Both siblings must be present and parsed by their own rule.
    #[derive(Debug, Deserialize)]
    struct Database {
        enabled: bool,
        #[serde(rename = " enabled")]
        spaced_enabled: bool,
    }

    let source = Arc::new(
        MapEnv::new()
            .with_var("APP_DATABASE__ENABLED", "1")
            .with_var("APP_DATABASE__ ENABLED", "True"),
    );
    let provider = CsvEnv::prefixed("APP_")
        .split("__")
        .with_source(source)
        .value_parser("database.enabled", strict_bool);

    let emitted: Emitted = Figment::new()
        .merge(provider)
        .extract()
        .context("a whitespace-bearing component must not invoke the sibling parser")?;

    ensure!(
        emitted.database.enabled,
        "the exact path must be parsed by the registered strict parser"
    );
    ensure!(
        emitted.database.spaced_enabled,
        "the spaced path must keep the default case-insensitive Boolean rule"
    );
    Ok(())
}
