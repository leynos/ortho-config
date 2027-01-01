//! Derive-level possible-value extraction for clap-backed documentation IR.

use anyhow::{Context, Result, anyhow, ensure};
use clap::Parser;
use clap::builder::{PossibleValuesParser, TypedValueParser, ValueParser, ValueParserFactory};
use ortho_config::{OrthoConfig, docs::OrthoConfigDocs};
use rstest::rstest;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::str::FromStr;

/// Shared choices for scalar, wrapper and precedence cases.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
enum Format {
    /// First choice and default for skipped fields.
    #[default]
    Json,
    /// Second choice in parser order.
    Yaml,
}

/// An unrelated enum guards against hard-coded output spellings.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
enum ArchiveFormat {
    /// First archive choice.
    Tar,
    /// Second archive choice.
    Zip,
}

/// A scalar with a factory and no enum or string conversion fallback.
#[derive(Debug, Clone, Deserialize, Serialize)]
struct FactoryFormat(String);

/// A parser convertible only through the contract required by clap.
struct FactoryParser;

impl ValueParserFactory for FactoryFormat {
    type Parser = FactoryParser;

    fn value_parser() -> Self::Parser {
        FactoryParser
    }
}

#[expect(
    clippy::from_over_into,
    reason = "exercise a clap factory that supports only Into<ValueParser>"
)]
impl Into<ValueParser> for FactoryParser {
    fn into(self) -> ValueParser {
        PossibleValuesParser::new(["tar", "zip"])
            .map(FactoryFormat)
            .into()
    }
}

/// A string parser without enumerated choices.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(transparent)]
struct FromStrOnly(String);

impl FromStr for FromStrOnly {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        Ok(Self(value.to_owned()))
    }
}

/// A collection outside the supported wrapper set.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(transparent)]
struct CustomCollection(Vec<String>);

impl FromStr for CustomCollection {
    type Err = std::convert::Infallible;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        Ok(Self(value.split(',').map(str::to_owned).collect()))
    }
}

/// A value requiring an explicit parser.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(transparent)]
struct ExplicitParserOnly(String);

/// Supply a valid parser for a type without an inferred clap parser.
fn parse_explicit_only(value: &str) -> std::result::Result<ExplicitParserOnly, String> {
    if value.is_empty() {
        return Err("expected a value".to_owned());
    }
    Ok(ExplicitParserOnly(value.to_owned()))
}

/// Exercise explicit parser precedence on a type with inferable choices.
fn parse_enum_with_custom_parser(value: &str) -> std::result::Result<Format, String> {
    match value {
        "json" => Ok(Format::Json),
        "yaml" => Ok(Format::Yaml),
        other => Err(format!("unknown format {other}")),
    }
}

/// Named and positional arguments covering the extraction rules.
#[derive(Debug, Parser, Serialize, Deserialize, OrthoConfig)]
#[ortho_config(prefix = "APP")]
struct ClapValues {
    #[arg(long)]
    scalar: Format,
    #[arg(long)]
    second_enum: ArchiveFormat,
    #[arg(long)]
    factory: FactoryFormat,
    #[arg(long)]
    optional: Option<Format>,
    #[arg(long)]
    list: Vec<Format>,
    #[arg(long)]
    optional_list: Option<Vec<Format>>,
    #[arg(skip)]
    #[ortho_config(skip_cli)]
    map: BTreeMap<String, Format>,
    #[arg(long)]
    custom_collection: CustomCollection,
    #[arg(long)]
    from_str_only: FromStrOnly,
    #[arg(value_name = "FORMAT")]
    positional: Format,
    #[arg(skip)]
    #[ortho_config(skip_cli)]
    skipped: Format,
    #[arg(long, value_parser = parse_explicit_only)]
    #[ortho_config(skip_cli)]
    explicit_parser: ExplicitParserOnly,
    #[arg(long)]
    #[ortho_config(value(type = "enum(Json, Yaml)"))]
    override_values: Format,
    #[arg(long, value_parser = parse_enum_with_custom_parser)]
    #[ortho_config(value(type = "enum(Json, Yaml)"))]
    parser_overrides_values: Format,
    #[arg(long, hide_possible_values = true)]
    hidden_values: Format,
    #[clap(short = 's', hide_possible_values = false)]
    short_only: Format,
    #[arg(long)]
    #[ortho_config(value(type = "string"))]
    text: Format,
    #[arg(long)]
    #[ortho_config(value(type = "enum()"))]
    empty: Format,
    #[arg(long)]
    #[ortho_config(value(type = "list(enum(Json))"))]
    restricted: Vec<Format>,
    #[arg(long)]
    switch: bool,
    #[arg(long, action = clap::ArgAction::Set)]
    boolean: bool,
}

/// A documentation-only field without an implicit parser.
#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "APP")]
struct DocsOnlyCustom {
    #[ortho_config(skip_cli)]
    custom: ExplicitParserOnly,
}

/// Read generated choices and distinguish absent flags from empty choice lists.
fn possible_values<T: OrthoConfigDocs>(name: &str) -> Result<Vec<String>> {
    let metadata = T::get_doc_metadata();
    let field = metadata
        .fields
        .iter()
        .find(|field| field.name == name)
        .ok_or_else(|| anyhow!("missing field {name}"))?;
    if matches!(name, "skipped" | "map") {
        ensure!(field.cli.is_none(), "{name} must be skipped");
        return Ok(Vec::new());
    }
    let cli = field
        .cli
        .as_ref()
        .with_context(|| format!("{name} must expose CLI metadata"))?;
    if name == "explicit_parser" {
        ensure!(
            cli.long.as_deref() == Some("explicit-parser"),
            "the explicit clap parser must remain published despite skip_cli"
        );
    }
    Ok(cli.possible_values.clone())
}

/// Check parser eligibility and precedence at the public metadata boundary.
#[rstest]
#[case::scalar("scalar", &["json", "yaml"])]
#[case::second_enum("second_enum", &["tar", "zip"])]
#[case::factory("factory", &["tar", "zip"])]
#[case::optional("optional", &["json", "yaml"])]
#[case::list("list", &["json", "yaml"])]
#[case::optional_list("optional_list", &["json", "yaml"])]
#[case::short_only("short_only", &["json", "yaml"])]
#[case::text("text", &[])]
#[case::empty("empty", &[])]
#[case::restricted("restricted", &["Json"])]
#[case::switch("switch", &[])]
#[case::boolean("boolean", &["true", "false"])]
#[case::skipped("skipped", &[])]
#[case::map("map", &[])]
#[case::custom_collection("custom_collection", &[])]
#[case::from_str_only("from_str_only", &[])]
#[case::positional("positional", &[])]
#[case::explicit_parser("explicit_parser", &[])]
#[case::override_values("override_values", &["Json", "Yaml"])]
#[case::parser_overrides_values("parser_overrides_values", &[])]
#[case::hidden_values("hidden_values", &[])]
fn clap_possible_values_follow_declaration_and_shape(
    #[case] field_name: &str,
    #[case] expected: &[&str],
) -> Result<()> {
    let actual = possible_values::<ClapValues>(field_name)?;
    ensure!(
        actual == expected,
        "expected {field_name} possible values {expected:?}, got {actual:?}"
    );
    Ok(())
}

/// Documentation alone must impose no clap parser bound.
#[test]
fn docs_only_custom_type_has_no_cli_values() -> Result<()> {
    let metadata = DocsOnlyCustom::get_doc_metadata();
    ensure!(metadata.ir_version == "2.2", "expected IR 2.2");
    let custom = metadata
        .fields
        .iter()
        .find(|field| field.name == "custom")
        .ok_or_else(|| anyhow!("missing custom field"))?;
    ensure!(custom.cli.is_none(), "skip_cli must omit CLI metadata");
    Ok(())
}
