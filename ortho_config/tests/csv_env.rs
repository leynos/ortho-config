//! Unit tests for the `CsvEnv` provider.
//!
//! Ensure that comma-separated environment variables are parsed into arrays
//! and that existing JSON strings remain intact. Nested keys are additionally
//! checked for deep merging: sibling variables under one parent must coexist,
//! and a parent that is both a scalar and an object must be reported.

use anyhow::{Context, Result, anyhow, ensure};
use figment::Figment;
use ortho_config::{CsvEnv, MapEnv, ScanEnvSource};
use rstest::rstest;
use serde::{Deserialize, de::DeserializeOwned};
use std::ffi::OsString;
use std::sync::Arc;

#[derive(Debug, Deserialize, serde::Serialize)]
struct Cfg {
    values: Vec<String>,
}

/// `CsvEnv` splits a comma-separated `VALUES` variable into a list, covering
/// the literal JSON array form and empty elements.
#[rstest]
#[case("A,B,C", vec!["A", "B", "C"])]
#[case("[\"x\",\"y\"]", vec!["x", "y"])]
#[case("A, B, C", vec!["A", "B", "C"])]
#[case("A,B,", vec!["A", "B", ""])]
#[case(",A,B", vec!["", "A", "B"])]
fn parses_lists(#[case] raw: &str, #[case] expected: Vec<&str>) -> Result<()> {
    let want: Vec<String> = expected.into_iter().map(str::to_owned).collect();
    let source = Arc::new(MapEnv::new().with_var("VALUES", raw));
    let cfg: Cfg = Figment::from(CsvEnv::raw().with_source(source))
        .extract()
        .context("failed to extract Cfg from CsvEnv")?;
    ensure!(
        cfg.values == want,
        "expected {:?}, got {:?}",
        want,
        cfg.values
    );
    Ok(())
}

/// A scalar that cannot be parsed as a list fails extraction rather than
/// silently producing a one-element (or empty) list.
#[rstest]
#[case("")]
#[case("single")]
fn fails_on_non_lists(#[case] raw: &str) -> Result<()> {
    let source = Arc::new(MapEnv::new().with_var("VALUES", raw));
    match Figment::from(CsvEnv::raw().with_source(source)).extract::<Cfg>() {
        Ok(cfg) => Err(anyhow!(
            "expected parse failure for {raw:?}, but succeeded with values {:?}",
            cfg.values
        )),
        Err(_) => Ok(()),
    }
}

#[derive(Debug, Deserialize)]
struct BoolCfg {
    flag: bool,
}

/// `CsvEnv` accepts the case-insensitive `true`/`false` spellings, including
/// surrounding whitespace, for a boolean field.
#[rstest]
#[case("true", true)]
#[case("false", false)]
#[case("TRUE", true)]
#[case("FALSE", false)]
#[case("True", true)]
#[case("False", false)]
#[case("  true  ", true)]
#[case("  false  ", false)]
fn parses_booleans(#[case] raw: &str, #[case] expected: bool) -> Result<()> {
    let source = Arc::new(MapEnv::new().with_var("FLAG", raw));
    let cfg: BoolCfg = Figment::from(CsvEnv::raw().with_source(source))
        .extract()
        .context("failed to extract BoolCfg from CsvEnv")?;
    ensure!(
        cfg.flag == expected,
        "expected {expected}, got {}",
        cfg.flag
    );
    Ok(())
}

/// A scan source that reports its variables in a chosen order.
///
/// `MapEnv` iterates a hash map, so it cannot show that the same variables
/// merge identically when visited in another order. This fixture makes the
/// visitation order explicit at the provider boundary.
#[derive(Debug)]
struct OrderedEnv {
    entries: Vec<(String, String)>,
}

impl OrderedEnv {
    fn new(pairs: &[(&str, &str)]) -> Self {
        let entries = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        Self { entries }
    }
}

impl ScanEnvSource for OrderedEnv {
    fn scan(&self) -> Vec<(OsString, OsString)> {
        self.entries
            .iter()
            .map(|(key, value)| (OsString::from(key), OsString::from(value)))
            .collect()
    }
}

/// Extract `T` through `CsvEnv` from `entries`, preserving their order.
fn extract_with<T: DeserializeOwned>(entries: &[(&str, &str)]) -> Result<T> {
    let source = Arc::new(OrderedEnv::new(entries));
    Figment::from(CsvEnv::raw().split("__").with_source(source))
        .extract()
        .context("failed to extract from CsvEnv")
}

#[derive(Debug, Deserialize)]
struct Database {
    url: String,
    pool_size: u32,
}

#[derive(Debug, Deserialize)]
struct SiblingCfg {
    database: Database,
}

/// `DATABASE__URL` and `DATABASE__POOL_SIZE` share the `database` parent, so
/// both must survive whichever variable is visited first.
#[test]
fn merges_sibling_nested_variables_in_either_order() -> Result<()> {
    let [url, pool_size] = [
        ("DATABASE__URL", "postgres://localhost/app"),
        ("DATABASE__POOL_SIZE", "8"),
    ];
    let forward = [url, pool_size];
    let backward = [pool_size, url];

    for entries in [forward, backward] {
        let cfg: SiblingCfg = extract_with(&entries).context("extract sibling nested variables")?;
        ensure!(
            cfg.database.url == "postgres://localhost/app",
            "the sibling URL was lost for order {entries:?}: got {:?}",
            cfg.database.url
        );
        ensure!(
            cfg.database.pool_size == 8,
            "the sibling pool size was lost for order {entries:?}: got {}",
            cfg.database.pool_size
        );
    }
    Ok(())
}

/// A parent supplied as a structured object merges with its child variables;
/// only a scalar parent conflicts with an object child. The parent uses
/// Figment's `key = value` object syntax, the form its value parser accepts.
#[test]
fn merges_a_structured_parent_with_child_variables() -> Result<()> {
    let cfg: SiblingCfg = extract_with(&[
        ("DATABASE", "{url = \"postgres://localhost/app\"}"),
        ("DATABASE__POOL_SIZE", "8"),
    ])
    .context("extract a structured parent and a child variable")?;

    ensure!(
        cfg.database.url == "postgres://localhost/app",
        "the parent object's leaf was lost: got {:?}",
        cfg.database.url
    );
    ensure!(
        cfg.database.pool_size == 8,
        "the child variable was lost: got {}",
        cfg.database.pool_size
    );
    Ok(())
}

#[derive(Debug, Deserialize)]
struct Pool {
    min: u32,
    max: u32,
}

#[derive(Debug, Deserialize)]
struct DeepDatabase {
    url: String,
    pool: Pool,
}

#[derive(Debug, Deserialize)]
struct DeepCfg {
    database: DeepDatabase,
}

/// Three-level keys must merge into one tree rather than replacing the
/// intermediate `database.pool` object built by a sibling variable.
#[test]
fn merges_three_level_keys_under_shared_parents() -> Result<()> {
    let cfg: DeepCfg = extract_with(&[
        ("DATABASE__URL", "postgres://localhost/app"),
        ("DATABASE__POOL__MIN", "2"),
        ("DATABASE__POOL__MAX", "8"),
    ])
    .context("extract three-level nested variables")?;

    ensure!(
        cfg.database.url == "postgres://localhost/app",
        "the top-level sibling was lost: got {:?}",
        cfg.database.url
    );
    ensure!(
        cfg.database.pool.min == 2,
        "the first three-level leaf was lost: got {}",
        cfg.database.pool.min
    );
    ensure!(
        cfg.database.pool.max == 8,
        "the second three-level leaf was lost: got {}",
        cfg.database.pool.max
    );
    Ok(())
}

#[derive(Debug, Deserialize)]
struct HostsDatabase {
    url: String,
    hosts: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct HostsCfg {
    database: HostsDatabase,
}

/// A CSV value at a nested leaf becomes an array without displacing the
/// sibling scalar leaf under the same parent.
#[test]
fn parses_csv_values_at_nested_leaves() -> Result<()> {
    let [hosts, url] = [
        ("DATABASE__HOSTS", "primary, replica"),
        ("DATABASE__URL", "postgres://localhost/app"),
    ];

    for entries in [[hosts, url], [url, hosts]] {
        let cfg: HostsCfg = extract_with(&entries)
            .with_context(|| format!("extract a CSV value at a nested leaf for {entries:?}"))?;
        ensure!(
            cfg.database.hosts == ["primary", "replica"],
            "the nested CSV value was not parsed as a list for order {entries:?}: got {:?}",
            cfg.database.hosts
        );
        ensure!(
            cfg.database.url == "postgres://localhost/app",
            "the sibling scalar leaf was lost for order {entries:?}: got {:?}",
            cfg.database.url
        );
    }
    Ok(())
}

/// A parent set to a scalar and a child set to an object cannot coexist, so
/// extraction must fail either way round with a diagnostic naming the key.
#[test]
fn reports_parent_scalar_child_object_conflicts() -> Result<()> {
    let parent = ("DATABASE", "postgres://localhost/app");
    let child = ("DATABASE__URL", "postgres://localhost/app");

    for entries in [[parent, child], [child, parent]] {
        let error = match extract_with::<SiblingCfg>(&entries) {
            Ok(cfg) => {
                return Err(anyhow!(
                    "expected a collision for order {entries:?}, but extracted {cfg:?}"
                ));
            }
            Err(error) => error,
        };
        let message = format!("{error:#}");

        ensure!(
            message.contains("`database`"),
            "diagnostic must name the conflicting key for order {entries:?}: {message}"
        );
        ensure!(
            message.contains("object") && message.contains("string"),
            "diagnostic must name both conflicting types for order {entries:?}: {message}"
        );
    }
    Ok(())
}
