//! Case-sensitivity contracts for `CsvEnv` per-field value parsers.
//!
//! A registered path is matched independently of the provider's key casing, so
//! a lower-case registration still applies when `lowercase(false)` preserves
//! an upper-case key.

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
