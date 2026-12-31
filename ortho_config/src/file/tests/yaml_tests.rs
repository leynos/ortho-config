//! YAML provider coverage.
//! Ensures `serde-saphyr` integration preserves YAML 1.2 semantics and reports
//! malformed input clearly.

use super::{TestRoot, test_root, to_anyhow};
use anyhow::{Result, ensure};
use camino::Utf8PathBuf;
use figment::Figment;
use rstest::rstest;

use crate::file::{SaphyrYaml, load_config_file};

#[rstest]
#[case("yes")]
#[case("Yes")]
#[case("YES")]
#[case("no")]
#[case("No")]
#[case("NO")]
#[case("on")]
#[case("On")]
#[case("ON")]
#[case("off")]
#[case("Off")]
#[case("OFF")]
fn yaml_legacy_boolean_literals_remain_strings(#[case] literal: &str) -> Result<()> {
    let path = Utf8PathBuf::from("config.yaml");
    let figment = Figment::from(SaphyrYaml::string(&path, format!("recipient: {literal}")));
    let recipient = figment
        .extract_inner::<String>("recipient")
        .map_err(anyhow::Error::new)?;
    ensure!(recipient == literal, "expected string literal {literal:?}");
    Ok(())
}

#[rstest]
#[case("true", true)]
#[case("false", false)]
fn yaml_respects_boolean_scalars(#[case] literal: &str, #[case] expected: bool) -> Result<()> {
    let path = Utf8PathBuf::from("config.yaml");
    let figment = Figment::from(SaphyrYaml::string(&path, format!("recipient: {literal}")));
    let recipient = figment
        .extract_inner::<bool>("recipient")
        .map_err(anyhow::Error::new)?;
    ensure!(recipient == expected, "expected boolean {expected}");
    Ok(())
}

/// Assert the file loader reads a real YAML file from disk, end to end.
///
/// The sibling tests above build a `Figment` from an in-memory string, which
/// exercises the provider but never the path handling. Writing the fixture
/// through the isolation root's `Dir` and loading its absolute path covers
/// the read, and would catch a loader that opened the path relative to the
/// process working directory.
#[rstest]
fn yaml_loader_reads_files_via_saphyr(test_root: Result<TestRoot>) -> Result<()> {
    let root = test_root?;
    root.dir.write("config.yaml", b"recipient: friend")?;
    let figment = to_anyhow(load_config_file(&root.root.join("config.yaml")))?
        .expect("expected configuration figment");
    let recipient = figment
        .extract_inner::<String>("recipient")
        .map_err(anyhow::Error::new)?;
    ensure!(recipient == "friend", "expected YAML file recipient");
    Ok(())
}

/// Assert a malformed file's error names the file it came from.
///
/// `load_config_file` canonicalizes the path before reading, so without the
/// name in the message a caller holding several candidate files could not
/// tell which one failed to parse. The fixture is deliberately truncated
/// mid-flow-sequence so the failure is a parse error, not a read error.
#[rstest]
fn yaml_loader_reports_parse_errors_with_paths(test_root: Result<TestRoot>) -> Result<()> {
    let root = test_root?;
    root.dir.write("config.yaml", b"recipient: [")?;
    let err = to_anyhow(load_config_file(&root.root.join("config.yaml")))
        .expect_err("expected load failure for invalid YAML");
    ensure!(
        err.to_string().contains("config.yaml"),
        "expected error to mention source path, got: {err}"
    );
    Ok(())
}

#[rstest]
#[case("recipient: first\nrecipient: second", "duplicate mapping key")]
#[case("recipient: [", "unclosed bracket")]
fn yaml_provider_surfaces_errors(#[case] contents: &str, #[case] expected: &str) -> Result<()> {
    let path = Utf8PathBuf::from("config.yaml");
    let figment = Figment::from(SaphyrYaml::string(&path, contents));
    let err = figment
        .extract::<crate::serde_json::Value>()
        .expect_err("expected YAML parsing failure");
    ensure!(
        err.to_string().contains(expected),
        "expected error to mention '{expected}', got: {err}"
    );
    Ok(())
}

/// A YAML spelling of a non-finite float, plain or quoted.
#[derive(Debug, Clone, Copy)]
enum NonFinite {
    Nan,
    Infinity,
    NegativeInfinity,
    QuotedNan,
}

impl NonFinite {
    /// Return the text written in the file and the string it must load as.
    const fn spelling(self) -> (&'static str, &'static str) {
        match self {
            Self::Nan => (".nan", ".nan"),
            Self::Infinity => (".inf", ".inf"),
            Self::NegativeInfinity => ("-.inf", "-.inf"),
            Self::QuotedNan => ("\".nan\"", ".nan"),
        }
    }
}

#[rstest]
#[case::nan(NonFinite::Nan)]
#[case::infinity(NonFinite::Infinity)]
#[case::negative_infinity(NonFinite::NegativeInfinity)]
#[case::quoted(NonFinite::QuotedNan)]
fn yaml_loader_keeps_non_finite_literals_as_strings(
    test_root: Result<TestRoot>,
    #[case] value: NonFinite,
) -> Result<()> {
    let (literal, expected) = value.spelling();
    let root = test_root?;
    root.dir
        .write("config.yaml", format!("threshold: {literal}"))?;
    let figment = to_anyhow(load_config_file(&root.root.join("config.yaml")))?
        .ok_or_else(|| anyhow::anyhow!("expected configuration figment"))?;
    let threshold = figment
        .extract_inner::<String>("threshold")
        .map_err(anyhow::Error::new)?;
    ensure!(threshold == expected, "unexpected value {threshold:?}");
    Ok(())
}

#[rstest]
fn yaml_loader_keeps_finite_floats_numeric(test_root: Result<TestRoot>) -> Result<()> {
    let root = test_root?;
    root.dir.write("config.yaml", b"threshold: 1.5")?;
    let figment = to_anyhow(load_config_file(&root.root.join("config.yaml")))?
        .ok_or_else(|| anyhow::anyhow!("expected configuration figment"))?;
    let threshold = figment
        .extract_inner::<f64>("threshold")
        .map_err(anyhow::Error::new)?;
    ensure!(
        threshold.total_cmp(&1.5).is_eq(),
        "unexpected value {threshold}"
    );
    Ok(())
}

// The top-level mapping is the first of the 32 admitted levels, so 31 nested
// sequences sit at the ceiling and 32 are one over it.
#[rstest]
#[case::at_limit(31, true)]
#[case::one_over(32, false)]
fn yaml_loader_applies_the_depth_ceiling(
    test_root: Result<TestRoot>,
    #[case] sequences: usize,
    #[case] admitted: bool,
) -> Result<()> {
    let root = test_root?;
    let document = format!("items: {}0{}", "[".repeat(sequences), "]".repeat(sequences));
    root.dir.write("config.yaml", document)?;
    match load_config_file(&root.root.join("config.yaml")) {
        Ok(figment) => ensure!(admitted && figment.is_some(), "accepted excess depth"),
        Err(error) => {
            let message = error.to_string();
            ensure!(
                !admitted
                    && message.contains("config.yaml")
                    && message.contains("Depth")
                    && message.contains("line "),
                "unexpected error {message}"
            );
        }
    }
    Ok(())
}

#[rstest]
#[case::word("key: null")]
#[case::empty("key:")]
fn yaml_loader_reads_null_as_an_absent_value(
    test_root: Result<TestRoot>,
    #[case] document: &str,
) -> Result<()> {
    let root = test_root?;
    root.dir.write("config.yaml", document)?;
    let figment = to_anyhow(load_config_file(&root.root.join("config.yaml")))?
        .ok_or_else(|| anyhow::anyhow!("expected configuration figment"))?;
    let key = figment
        .extract_inner::<Option<String>>("key")
        .map_err(anyhow::Error::new)?;
    ensure!(key.is_none(), "expected no value, got {key:?}");
    Ok(())
}

// The merge-key rules give the earlier source precedence.
#[rstest]
fn yaml_loader_prefers_the_earlier_merge_source(test_root: Result<TestRoot>) -> Result<()> {
    let root = test_root?;
    root.dir.write(
        "config.yaml",
        b"a: &a {x: 1}\nb: &b {x: 2}\nmerged:\n  <<: [*a, *b]\n",
    )?;
    let figment = to_anyhow(load_config_file(&root.root.join("config.yaml")))?
        .ok_or_else(|| anyhow::anyhow!("expected configuration figment"))?;
    let value = figment
        .extract_inner::<u8>("merged.x")
        .map_err(anyhow::Error::new)?;
    ensure!(value == 1, "expected the earlier source, got {value}");
    Ok(())
}
