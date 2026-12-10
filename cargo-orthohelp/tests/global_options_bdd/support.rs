//! Scenario state and fixture builders for the global option scenarios.
//!
//! The scenarios build a compiled [`AgentContext`] in process and call the
//! public rule, so they exercise the reusable API a consumer would call. They
//! deliberately never start the built tool: this binary spawns no child Cargo,
//! because it is not in the nested-build warm-up set.
//!
//! State is accumulated by `Given` steps and read by `When` and `Then` steps, so
//! scenario order inside a file is significant but scenario order across files
//! is not.

use cargo_orthohelp::policy::PolicyReport;
use ortho_config::agent_context::PolicyException;
use ortho_config::{AgentCommand, AgentContext, AgentInput, InteractionMode, MutationEffect};

use rstest::fixture;
use rstest_bdd::Slot;
use rstest_bdd_macros::ScenarioState;

/// Error type for step failures.
pub(crate) type StepError = Box<dyn std::error::Error + Send + Sync>;

/// Result type for step operations.
pub(crate) type StepResult<T> = Result<T, StepError>;

/// Scenario state for the global option rules.
#[derive(Debug, Default, ScenarioState)]
pub(crate) struct GlobalOptionsState {
    /// The command tree built by `Given` steps.
    pub(crate) context: Slot<AgentContext>,
    /// The report produced by the `When` step.
    pub(crate) report: Slot<PolicyReport>,
}

/// Provides empty state for one scenario.
///
/// The fixture is named `state` because `rstest-bdd` injects a fixture into the
/// step parameter of the same name, which every step here calls `state`.
#[fixture]
pub(crate) fn state() -> GlobalOptionsState {
    GlobalOptionsState::default()
}

/// Returns the context, creating an empty one on first use.
///
/// Cloning keeps the slot's value intact for later steps; the context is small
/// and the scenarios read it more than once.
pub(crate) fn context_of(state: &GlobalOptionsState) -> AgentContext {
    state
        .context
        .with_ref(Clone::clone)
        .unwrap_or_else(|| AgentContext::new("global-options-scenario"))
}

/// Stores a context back after a step mutated its copy.
pub(crate) fn store_context(state: &mut GlobalOptionsState, context: AgentContext) {
    state.context.set(context);
}

/// Builds an inert command at `path` carrying no inputs.
///
/// The behaviour declaration stays non-interactive and read-only so no other
/// rule could contribute a finding to a report built from this context.
pub(crate) fn command_at(path: &[&str]) -> AgentCommand {
    AgentCommand {
        path: path.iter().map(|segment| (*segment).to_owned()).collect(),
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
        renderer: ortho_config::RendererContract::default(),
        output: None,
    }
}

/// One option declaration a scenario states.
///
/// The three parts always travel together, and grouping them keeps a step and
/// its builder to one argument instead of three.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Declaration<'a> {
    /// Long name the option declares.
    pub(crate) spelling: &'a str,
    /// Declared value type, if any.
    pub(crate) value_type: Option<&'a str>,
    /// Declared enumerated values.
    pub(crate) values: &'a [String],
}

impl<'a> Declaration<'a> {
    /// A boolean declaration with no enumerated values.
    pub(crate) const fn boolean(spelling: &'a str) -> Self {
        Self {
            spelling,
            value_type: Some("bool"),
            values: &[],
        }
    }

    /// A declaration whose value type the fixture does not state.
    pub(crate) const fn without_values(spelling: &'a str) -> Self {
        Self {
            spelling,
            value_type: None,
            values: &[],
        }
    }

    /// A string declaration carrying enumerated values.
    pub(crate) const fn enumerated(spelling: &'a str, values: &'a [String]) -> Self {
        Self {
            spelling,
            value_type: Some("string"),
            values,
        }
    }
}

/// Builds an agent input from a declaration.
pub(crate) fn input_for(declaration: Declaration<'_>) -> AgentInput {
    AgentInput {
        name: declaration.spelling.replace('-', "_"),
        long: Some(declaration.spelling.to_owned()),
        value_type: declaration.value_type.map(str::to_owned),
        required: false,
        default: None,
        enum_values: declaration.values.to_vec(),
        positional: None,
        value_name: None,
        short: None,
        last: false,
    }
}

/// Returns the command at `path`, adding it when absent.
///
/// A `Given` step may name a command before or after another step names the
/// same path, so the builder is idempotent rather than order-dependent.
pub(crate) fn ensure_command(context: &mut AgentContext, path: &[&str]) -> usize {
    let wanted: Vec<String> = path.iter().map(|segment| (*segment).to_owned()).collect();
    if let Some(index) = context
        .commands
        .iter()
        .position(|command| command.path == wanted)
    {
        return index;
    }
    context.commands.push(command_at(path));
    context.commands.len().saturating_sub(1)
}

/// Parses a comma-separated value list from a step argument.
pub(crate) fn values_of(list: &str) -> Vec<String> {
    list.split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Adds one input to the command at `path`.
pub(crate) fn declare_input(
    context: &mut AgentContext,
    path: &[&str],
    input: AgentInput,
) -> StepResult<()> {
    let index = ensure_command(context, path);
    let command = context
        .commands
        .get_mut(index)
        .ok_or("the command at the requested path should exist")?;
    command.inputs.push(input);
    Ok(())
}

/// Adds one wire exception to the context's advertised policy.
pub(crate) fn declare_exception(context: &mut AgentContext, exception: PolicyException) {
    context.policy.exceptions.push(exception);
}
