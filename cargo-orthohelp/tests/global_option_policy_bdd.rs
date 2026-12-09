//! Behavioural scenarios for the human-facing global option glossary rules.
//!
//! The scenarios build a compiled agent context in process and call the public
//! rule group, so they exercise the API a consumer composes rather than a
//! hand-rolled approximation of it. They do not spawn the binary: the
//! end-to-end target proves the real derive → bridge → agent-context → rule
//! path, and keeping that path out of this binary keeps it off the nested-build
//! warm-up set it does not belong to.
//!
//! Scenario state and fixture builders live in [`support`]; step definitions
//! live in [`steps`]. `rstest-bdd` discovers steps through `inventory`, so a
//! step compiled into this binary is visible to these scenarios whichever
//! module defines it.

#[path = "global_options_bdd/support.rs"]
mod support;

#[path = "global_options_bdd/steps.rs"]
mod steps;

use rstest_bdd_macros::scenarios;

use support::{GlobalOptionsState, state};

scenarios!(
    "tests/features/global_option_policy.feature",
    fixtures = [state: GlobalOptionsState]
);
