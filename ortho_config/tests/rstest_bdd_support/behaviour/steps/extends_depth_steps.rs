//! Steps for the `extends` depth bound and near-limit cycles.
//!
//! The ordinary inheritance scenarios live in [`super::extends_steps`]; this
//! module owns the boundary cases so that file stays within the repository's
//! 400-line cap. Both modules share the fixture and loader wiring.

use std::fmt::Write as _;

use super::common::SlotTakeOrExt;
use super::extends_steps::{load_with_flag, write_fixture};
use super::value_parsing::normalize_scalar;
use crate::rstest_bdd_support::scenario_state::ExtendsContext;
use anyhow::{Result, anyhow, ensure};
use cap_std::fs::Dir;
use ortho_config::{MAX_EXTENDS_DEPTH, OrthoError};
use rstest_bdd::Slot;
use rstest_bdd_macros::{given, then, when};

/// The file the loader selects as the entry of every generated chain.
const ENTRY_FILE: &str = ".ddlint.toml";

/// The chain depth used to prove that a long acyclic chain still loads.
const LONG_CHAIN_DEPTH: usize = 32;

/// Write a TOML `extends` chain whose entry is [`ENTRY_FILE`].
///
/// `link_0` is the root ancestor; each later link extends the one before it,
/// and the entry file extends the last link. Every file carries a distinct
/// `rules` entry, so the merged list proves layer order.
fn write_chain(dir: &Dir, depth: usize) -> Result<()> {
    ensure!(depth >= 1, "a chain must contain at least the entry file");
    for index in 0..depth - 1 {
        let mut body = format!("rules = [\"link-{index}\"]\n");
        if index > 0 {
            writeln!(body, "extends = \"link_{}.toml\"", index - 1)?;
        }
        write_fixture(dir, &format!("link_{index}.toml"), &body)?;
    }
    let entry = depth - 1;
    let mut body = format!("rules = [\"link-{entry}\"]\n");
    if entry > 0 {
        writeln!(body, "extends = \"link_{}.toml\"", entry - 1)?;
    }
    write_fixture(dir, ENTRY_FILE, &body)
}

/// Mark a scenario's given flag, rejecting a second initialisation.
fn set_flag(flag: &Slot<()>, label: &str) -> Result<()> {
    ensure!(flag.is_empty(), "{label} already initialised");
    flag.set(());
    Ok(())
}

#[given("a configuration file extending a chain at the depth limit")]
fn create_depth_limit_chain(extends_context: &ExtendsContext) -> Result<()> {
    set_flag(
        &extends_context.depth_limit_flag,
        "depth-limit configuration",
    )
}

#[given("a configuration file extending a chain beyond the depth limit")]
fn create_over_deep_chain(extends_context: &ExtendsContext) -> Result<()> {
    set_flag(
        &extends_context.beyond_depth_flag,
        "over-deep configuration",
    )
}

#[given("a configuration file extending a long acyclic chain")]
fn create_long_chain(extends_context: &ExtendsContext) -> Result<()> {
    set_flag(&extends_context.long_chain_flag, "long-chain configuration")
}

#[given("a configuration file with a cycle near the depth limit")]
fn create_near_limit_cycle(extends_context: &ExtendsContext) -> Result<()> {
    set_flag(
        &extends_context.near_limit_cycle_flag,
        "near-limit cycle configuration",
    )
}

#[when("the depth-limited configuration is loaded")]
fn load_depth_limited(extends_context: &ExtendsContext) -> Result<()> {
    load_with_flag(
        &extends_context.depth_limit_flag,
        "depth-limit configuration",
        |dir| write_chain(dir, MAX_EXTENDS_DEPTH),
        extends_context,
    )
}

#[when("the over-deep configuration is loaded")]
fn load_over_deep(extends_context: &ExtendsContext) -> Result<()> {
    load_with_flag(
        &extends_context.beyond_depth_flag,
        "over-deep configuration",
        |dir| write_chain(dir, MAX_EXTENDS_DEPTH + 1),
        extends_context,
    )
}

#[when("the long-chain configuration is loaded")]
fn load_long_chain(extends_context: &ExtendsContext) -> Result<()> {
    load_with_flag(
        &extends_context.long_chain_flag,
        "long-chain configuration",
        |dir| write_chain(dir, LONG_CHAIN_DEPTH),
        extends_context,
    )
}

#[when("the near-limit cycle configuration is loaded")]
fn load_near_limit_cycle(extends_context: &ExtendsContext) -> Result<()> {
    load_with_flag(
        &extends_context.near_limit_cycle_flag,
        "near-limit cycle configuration",
        |dir| {
            write_chain(dir, MAX_EXTENDS_DEPTH)?;
            // Close the loop at the deepest admitted file, where the depth
            // check would also apply; the cycle must be reported instead.
            write_fixture(
                dir,
                "link_0.toml",
                &format!("rules = [\"link-0\"]\nextends = \"{ENTRY_FILE}\"\n"),
            )
        },
        extends_context,
    )
}

/// Read the merged rules, failing when the load did not succeed.
fn inherited_rules(extends_context: &ExtendsContext) -> Result<Vec<String>> {
    extends_context
        .result
        .with_ref(|result| match result {
            Ok(cfg) => Ok(cfg.rules.clone()),
            Err(err) => Err(err.to_string()),
        })
        .ok_or_else(|| anyhow!("configuration result unavailable"))?
        .map_err(anyhow::Error::msg)
}

#[then("the inherited rule count is {count}")]
fn inherited_rule_count(extends_context: &ExtendsContext, count: String) -> Result<()> {
    let expected: usize = normalize_scalar(&count)
        .parse()
        .map_err(|err| anyhow!("invalid rule count {count:?}: {err}"))?;
    let actual = inherited_rules(extends_context)?.len();
    ensure!(
        actual == expected,
        "unexpected rule count {actual}; expected {expected}"
    );
    Ok(())
}

/// Which end of the inherited rule list a step asserts.
#[derive(Clone, Copy, Debug)]
enum RuleEnd {
    First,
    Last,
}

impl RuleEnd {
    /// Select this end from the inherited rules.
    fn pick(self, rules: &[String]) -> Option<&String> {
        match self {
            Self::First => rules.first(),
            Self::Last => rules.last(),
        }
    }
}

/// Assert the inherited rule at `end` equals `rule`.
fn assert_inherited_rule(extends_context: &ExtendsContext, end: RuleEnd, rule: &str) -> Result<()> {
    let expected = normalize_scalar(rule);
    let rules = inherited_rules(extends_context)?;
    let actual = end
        .pick(&rules)
        .ok_or_else(|| anyhow!("the chain inherited no rules"))?;
    ensure!(
        actual == &expected,
        "unexpected {end:?} rule {actual:?}; expected {expected:?}"
    );
    Ok(())
}

#[then("the first inherited rule is {rule}")]
fn first_inherited_rule(extends_context: &ExtendsContext, rule: String) -> Result<()> {
    assert_inherited_rule(extends_context, RuleEnd::First, &rule)
}

#[then("the last inherited rule is {rule}")]
fn last_inherited_rule(extends_context: &ExtendsContext, rule: String) -> Result<()> {
    assert_inherited_rule(extends_context, RuleEnd::Last, &rule)
}

/// The extends failure a step asserts.
#[derive(Clone, Copy, Debug)]
enum ExpectedExtendsError {
    DepthLimit,
    Cycle,
}

impl ExpectedExtendsError {
    /// Name the diagnosis in a failure message.
    const fn describe(self) -> &'static str {
        match self {
            Self::DepthLimit => "a depth-limit error",
            Self::Cycle => "a cyclic extends error",
        }
    }

    /// Whether `error` is the expected variant.
    fn matches(self, error: &OrthoError) -> bool {
        match self {
            Self::DepthLimit => matches!(error, OrthoError::ExtendsDepthExceeded { .. }),
            Self::Cycle => matches!(error, OrthoError::CyclicExtends { .. }),
        }
    }
}

/// Assert the scenario's load failed with `expected`.
fn expect_extends_error(
    extends_context: &ExtendsContext,
    expected: ExpectedExtendsError,
) -> Result<()> {
    let result = extends_context
        .result
        .take_or("configuration result unavailable")?;
    let error = match result {
        Ok(cfg) => {
            return Err(anyhow!(
                "expected {}, but the configuration loaded: {cfg:?}",
                expected.describe()
            ));
        }
        Err(err) => err,
    };
    ensure!(
        expected.matches(&error),
        "expected {}, received {error:?}",
        expected.describe()
    );
    Ok(())
}

#[then("a depth-limit error occurs")]
fn depth_limit_error_occurs(extends_context: &ExtendsContext) -> Result<()> {
    expect_extends_error(extends_context, ExpectedExtendsError::DepthLimit)
}

#[then("a cyclic extends error occurs")]
fn cyclic_error_occurs(extends_context: &ExtendsContext) -> Result<()> {
    expect_extends_error(extends_context, ExpectedExtendsError::Cycle)
}
