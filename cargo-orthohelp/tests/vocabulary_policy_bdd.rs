//! Behavioural scenarios for the off-policy vocabulary rules.
//!
//! The scenarios build a compiled [`AgentContext`] in process and call the
//! public [`check_vocabulary`] rule, so they exercise the reusable API a
//! consumer calls rather than a CLI path that does not exist yet. They
//! deliberately do not go through `--check-agent-native`: that path evaluates
//! configuration only and carries no command metadata to lint.
//!
//! Scenario state and the fixture builders live here; the step definitions live
//! in the `steps` submodule. `rstest-bdd` discovers steps through `inventory`,
//! so a step compiled into this binary is visible to these scenarios whichever
//! module defines it.

use cargo_orthohelp::policy::PolicyReport;
use ortho_config::agent_context::PolicyException;
use ortho_config::{AgentCommand, AgentInput, InteractionMode, MutationEffect, RendererContract};
use rstest::fixture;
use rstest_bdd::Slot;
use rstest_bdd_macros::{ScenarioState, scenarios};

/// The crate root's children live beside it, so the step module needs an
/// explicit path to stay colocated with this file's own directory.
#[path = "vocabulary_policy_bdd/steps.rs"]
mod steps;

/// Error type for step definition failures.
pub(crate) type StepError = Box<dyn std::error::Error + Send + Sync>;

/// Result type for step definition operations.
pub(crate) type StepResult<T> = Result<T, StepError>;

/// Scenario state accumulated by the steps.
#[derive(Debug, Default, ScenarioState)]
struct VocabularyPolicyContext {
    /// Commands declared by the `Given` steps.
    pub(crate) commands: Slot<Vec<AgentCommand>>,
    /// Wire exceptions the agent context advertises.
    pub(crate) exceptions: Slot<Vec<PolicyException>>,
    /// The single report produced by the `When` step.
    pub(crate) report: Slot<PolicyReport>,
}

/// Creates the empty scenario state for each scenario.
///
/// `rstest-bdd` injects a fixture into a step whose parameter name matches it,
/// so the fixture is named `context` to match every step.
#[fixture]
fn context() -> VocabularyPolicyContext {
    VocabularyPolicyContext::default()
}

scenarios!(
    "tests/features/vocabulary_policy.feature",
    fixtures = [context: VocabularyPolicyContext]
);

/// Splits a space-separated command path into its segments.
pub(crate) fn segments(path: &str) -> Vec<String> {
    path.split(' ').map(str::to_owned).collect()
}

/// Builds one option input with the supplied long name and declared values.
pub(crate) fn option(long: &str, values: &[&str]) -> AgentInput {
    AgentInput {
        name: long.trim_start_matches('-').to_owned(),
        long: Some(long.to_owned()),
        value_type: None,
        required: false,
        default: None,
        enum_values: values.iter().map(|value| (*value).to_owned()).collect(),
        positional: None,
        value_name: None,
        short: None,
        last: false,
    }
}

/// Builds one path-typed option input with no declared values.
pub(crate) fn path_option(long: &str) -> AgentInput {
    AgentInput {
        value_type: Some("path".to_owned()),
        enum_values: Vec::new(),
        ..option(long, &[])
    }
}

/// Builds an inert command for the supplied space-separated path.
///
/// The command declares no interaction or mutation semantics beyond the inert
/// defaults, so the vocabulary rules are the only possible source of findings.
pub(crate) fn build_command(path: &str) -> AgentCommand {
    AgentCommand {
        path: segments(path),
        summary: None,
        canonical_verb: None,
        inputs: Vec::new(),
        output_modes: Vec::new(),
        interaction_mode: InteractionMode::NonInteractive,
        mutation_effect: MutationEffect::ReadOnly,
        bypass_flag: None,
        dry_run_flag: None,
        async_submission: None,
        delivery_route: None,
        pagination: None,
        examples: Vec::new(),
        renderer: RendererContract::default(),
        output: None,
    }
}
