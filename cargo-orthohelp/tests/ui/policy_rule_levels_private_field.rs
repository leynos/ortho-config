//! Compile-fail test for `RuleLevels` construction outside the crate.
//!
//! `RuleLevels` keeps its map in a private `levels` field, so a downstream
//! struct literal cannot bypass the validated constructors
//! (`RuleLevels::try_new` or deserialization).

use cargo_orthohelp::policy::RuleLevels;

fn main() {
    let _levels = RuleLevels {
        levels: std::collections::BTreeMap::new(),
    };
}
