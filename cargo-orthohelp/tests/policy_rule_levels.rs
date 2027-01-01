//! Behavioural scenarios for per-rule policy severity levels.

#[path = "../../ortho_config/tests/documentation_examples/cargo_environment.rs"]
mod cargo_environment;
#[path = "../../ortho_config/tests/documentation_examples/process_runner_support.rs"]
mod process_runner;
#[path = "../../ortho_config/tests/documentation_examples/process_runner_execution_policy.rs"]
mod process_runner_execution_policy;

mod fixtures;
#[path = "fixtures/policy_levels.rs"]
mod policy_levels;

mod rstest_bdd_support {
    //! Shared BDD harness modules wired into this target.
    pub mod behaviour {
        //! Shared policy, command and cache step definitions.
        #[expect(
            dead_code,
            reason = "shared BDD harness exposes more than this target calls"
        )]
        #[path = "steps.rs"]
        mod steps;
        #[expect(
            dead_code,
            reason = "shared BDD harness exposes more than this target calls"
        )]
        #[path = "steps_cache.rs"]
        mod steps_cache;
        #[expect(
            dead_code,
            reason = "shared BDD harness exposes more than this target calls"
        )]
        #[path = "steps_cmd.rs"]
        mod steps_cmd;
        #[path = "steps_rule_levels.rs"]
        pub mod steps_rule_levels;
    }
}

use rstest_bdd_macros::scenarios;
use rstest_bdd_support::behaviour::steps_rule_levels::{RuleLevelsState, state};

scenarios!(
    "tests/features/policy_rule_levels.feature",
    fixtures = [state: RuleLevelsState]
);
