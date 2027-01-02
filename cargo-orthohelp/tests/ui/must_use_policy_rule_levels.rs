//! Compile-fail test for the policy rule-level API's `#[must_use]` items.
//!
//! Resolution produces the pair of policy configuration and evaluator inputs,
//! and the rule-level accessors answer questions whose answer is the whole
//! reason for the call. `unused_must_use` must reject each of them.

#![deny(unused_must_use)]

use cargo_orthohelp::policy::config::PolicyConfigMetadata;
use cargo_orthohelp::policy::{PolicyInputs, RuleLevels};

fn main() {
    let metadata = PolicyConfigMetadata::default();
    metadata.advertisement();
    let levels = RuleLevels::default();
    levels.is_empty();
    levels.level_for("agent-native.config.redundant-exception");
    levels.len();
    levels.iter();
    let inputs = PolicyInputs::with_rule_levels(RuleLevels::default());
    inputs.rule_levels();
    PolicyInputs::with_rule_levels(RuleLevels::default());
    metadata.resolve();
}
