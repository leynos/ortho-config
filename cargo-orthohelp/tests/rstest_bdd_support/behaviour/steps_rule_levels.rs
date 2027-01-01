//! Step definitions for per-rule policy severity scenarios.

use std::time::{Duration, Instant};

use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use cargo_orthohelp::policy::rules::behaviour::check_behaviour;
use cargo_orthohelp::policy::{PolicyInputs, PolicyMode, PolicyReport, PolicySeverity, RuleLevels};
use ortho_config::{AgentCommand, AgentContext, InteractionMode, MutationEffect, RendererContract};
use rstest::fixture;
use rstest_bdd::Slot;
use rstest_bdd_macros::{ScenarioState, given, then, when};
use serde_json::Value;

use super::steps::{
    OrthoHelpContext, SCENARIO_TIMEOUT_SECS, StepResult, get_out_dir, run_orthohelp,
};
use crate::policy_levels::IsolatedPolicyPackage;

const WARN_RULES: &str = "[package.metadata.ortho_config.policy.rules]\n\"agent-native.config.redundant-exception\" = \"deny\"\n";
const UNKNOWN_RULES: &str =
    "[package.metadata.ortho_config.policy.rules]\n\"agent-native.config.typo\" = \"deny\"\n";
const ISOLATED_WARN: &str = "orthohelp_policy_warn_fixture";
const ISOLATED_OFF: &str = "orthohelp_policy_off_fixture";

/// Scenario state for per-rule policy severity scenarios.
#[derive(Debug, Default, ScenarioState)]
pub struct RuleLevelsState {
    /// Isolated package used by CLI scenarios.
    isolated: Slot<IsolatedPolicyPackage>,
    /// `OrthoHelp` context for CLI scenarios.
    orthohelp: Slot<OrthoHelpContext>,
    /// In-process command context for the sibling rule scenario.
    command_context: Slot<AgentContext>,
    /// Report produced by the in-process sibling rule scenario.
    report: Slot<PolicyReport>,
}

/// Provides empty scenario state.
#[fixture]
pub fn state() -> RuleLevelsState {
    RuleLevelsState::default()
}

fn setup_orthohelp(state: &mut RuleLevelsState, extra_toml: &str, package: &str) -> StepResult<()> {
    let isolated = crate::policy_levels::isolated_policy_package(package, extra_toml)?;
    let ctx = OrthoHelpContext::default();
    ctx.workspace_root.set(isolated.root.clone());
    ctx.target_dir.set(isolated.root.clone());
    ctx.deadline
        .set(Instant::now() + Duration::from_secs(SCENARIO_TIMEOUT_SECS));
    ctx.out_dir.set(tempfile::tempdir()?);
    state.orthohelp.set(ctx);
    state.isolated.set(isolated);
    Ok(())
}

fn run_check(state: &mut RuleLevelsState, extra: &[&str]) -> StepResult<()> {
    let mut args = vec!["--check-agent-native"];
    args.extend_from_slice(extra);
    let run = state.orthohelp.with_mut(|ctx| -> StepResult<()> {
        let output = run_orthohelp(ctx, &args)?;
        ctx.last_output.set(output);
        Ok(())
    });
    let outcome = run.ok_or("orthohelp scenario context should be set")?;
    outcome?;
    Ok(())
}

fn read_report(state: &RuleLevelsState) -> StepResult<Value> {
    let out_dir = state
        .orthohelp
        .with_ref(get_out_dir)
        .ok_or("orthohelp scenario context should be set")??;
    let dir = Dir::open_ambient_dir(&out_dir, ambient_authority())?;
    let content = dir.read_to_string("policy-report.json")?;
    Ok(serde_json::from_str(&content)?)
}

fn exit_code(state: &RuleLevelsState) -> StepResult<Option<i32>> {
    state
        .orthohelp
        .with_ref(|ctx| ctx.last_output.with_ref(|output| output.status.code()))
        .flatten()
        .ok_or_else(|| "process output should be recorded".into())
}

/// Reads one integer summary count from a policy report without indexing.
fn summary_count(report: &Value, bucket: &str) -> Option<i64> {
    report
        .get("summary")
        .and_then(|summary| summary.get(bucket))
        .and_then(Value::as_i64)
}

#[given("a warn package with one redundant exception set to deny")]
fn warn_package_rule(state: &mut RuleLevelsState) -> StepResult<()> {
    setup_orthohelp(state, WARN_RULES, ISOLATED_WARN)
}

#[given("an off package with an unknown rule identifier")]
fn off_package_unknown_rule(state: &mut RuleLevelsState) -> StepResult<()> {
    setup_orthohelp(state, UNKNOWN_RULES, ISOLATED_OFF)
}

#[given("an interactive delete command without a bypass")]
fn interactive_delete_command(state: &mut RuleLevelsState) {
    let mut context = AgentContext::new("rule-levels-scenario");
    context.commands.push(AgentCommand {
        path: vec!["demo".to_owned(), "delete".to_owned()],
        summary: None,
        canonical_verb: None,
        inputs: Vec::new(),
        output_modes: Vec::new(),
        interaction_mode: InteractionMode::Interactive,
        mutation_effect: MutationEffect::Delete,
        bypass_flag: None,
        dry_run_flag: None,
        async_submission: None,
        delivery_route: None,
        pagination: None,
        examples: Vec::new(),
        renderer: RendererContract::default(),
        output: None,
    });
    state.command_context.set(context);
}

#[when("the configuration check runs")]
fn configuration_check_runs(state: &mut RuleLevelsState) -> StepResult<()> {
    run_check(state, &[])
}

#[when("the configuration check runs with mode deny")]
fn configuration_check_runs_deny(state: &mut RuleLevelsState) -> StepResult<()> {
    run_check(state, &["--policy-mode", "deny"])
}

#[when("only the destructive bypass rule is off in deny mode")]
fn destructive_bypass_off(state: &mut RuleLevelsState) -> StepResult<()> {
    let context = state
        .command_context
        .with_ref(Clone::clone)
        .ok_or("command context should be set")?;
    let inputs = PolicyInputs::with_rule_levels(
        RuleLevels::try_new([(
            "agent-native.behaviour.destructive-bypass",
            PolicySeverity::Off,
        )])
        .map_err(|error| format!("inventory identifier should be valid: {error}"))?,
    );
    state
        .report
        .set(check_behaviour(&context, PolicyMode::Deny, &inputs));
    Ok(())
}

#[then("the report contains one denial and the process succeeds")]
fn report_denial_and_success(state: &mut RuleLevelsState) -> StepResult<()> {
    let report = read_report(state)?;
    assert_eq!(
        summary_count(&report, "deny"),
        Some(1),
        "one deny row expected"
    );
    assert_eq!(
        summary_count(&report, "warn"),
        Some(0),
        "no warn row expected"
    );
    assert_eq!(exit_code(state)?, Some(0), "process should succeed");
    Ok(())
}

#[then("the report is written before exit 1")]
fn report_before_exit_one(state: &mut RuleLevelsState) -> StepResult<()> {
    let report = read_report(state)?;
    assert_eq!(
        summary_count(&report, "deny"),
        Some(1),
        "one deny row expected"
    );
    assert_eq!(exit_code(state)?, Some(1), "process should exit 1");
    Ok(())
}

#[then("metadata parsing fails without a report")]
fn metadata_parse_failure(state: &mut RuleLevelsState) -> StepResult<()> {
    let (status, stderr) = state
        .orthohelp
        .with_ref(|ctx| {
            ctx.last_output
                .with_ref(|output| (output.status.code(), output.stderr.clone()))
        })
        .flatten()
        .ok_or("process output should be recorded")?;
    assert_eq!(status, Some(1), "parse failure should exit 1");
    let stderr_text = String::from_utf8_lossy(&stderr);
    assert!(
        stderr_text.contains("MetadataJson"),
        "metadata parse error expected: {stderr_text}"
    );
    let out_dir = state
        .orthohelp
        .with_ref(get_out_dir)
        .ok_or("context set")??;
    let dir = Dir::open_ambient_dir(&out_dir, ambient_authority())?;
    assert!(
        !dir.exists("policy-report.json"),
        "no report on parse failure"
    );
    assert!(
        !dir.exists("agent-context.json"),
        "no generation on parse failure"
    );
    Ok(())
}

#[then("the prompt bypass denial remains")]
fn prompt_bypass_remains(state: &mut RuleLevelsState) -> StepResult<()> {
    let report = state
        .report
        .with_ref(Clone::clone)
        .ok_or("report should be set")?;
    assert_eq!(
        report.results.len(),
        1,
        "only prompt bypass should remain: {:#?}",
        report.results
    );
    let row = report
        .results
        .first()
        .ok_or("one prompt bypass result expected")?;
    assert_eq!(
        row.rule_id, "agent-native.behaviour.prompt-bypass",
        "prompt rule remains"
    );
    assert_eq!(row.severity, PolicySeverity::Deny, "prompt denial remains");
    Ok(())
}
