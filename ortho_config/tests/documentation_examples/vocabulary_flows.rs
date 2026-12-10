//! Run-time contract for the users'-guide vocabulary-lint example.
//!
//! The example reads `agent-context.json` from its working directory, so the
//! flow stages a context with two off-policy spellings and compares the printed
//! lines with what the guide promises: one finding per spelling, each naming
//! its canonical replacement.

use anyhow::{Context, Result, ensure};
use ortho_config::serde_json;
use ortho_config::{
    AgentCommand, AgentContext, AgentInput, InteractionMode, MutationEffect, RendererContract,
};
use std::path::Path;

use crate::workspace::{ExampleId, ExampleWorkspace, RunFile};

/// The documented example this flow stages input for.
const ID: &str = "guide-check-vocabulary";

/// Builds an `info` command declaring `--format json`.
fn off_policy_context() -> AgentContext {
    let mut context = AgentContext::new("acme");
    context.commands.push(AgentCommand {
        path: vec!["acme".to_owned(), "info".to_owned()],
        summary: None,
        canonical_verb: None,
        inputs: vec![AgentInput {
            name: "format".to_owned(),
            long: Some("format".to_owned()),
            value_type: None,
            required: false,
            default: None,
            enum_values: vec!["json".to_owned(), "yaml".to_owned()],
            positional: None,
            value_name: None,
            short: None,
            last: false,
        }],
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
    });
    context
}

/// The example reports both findings with their canonical replacements.
pub(super) fn assert_vocabulary_check_flow(workspace: &mut ExampleWorkspace) -> Result<()> {
    let context_json =
        serde_json::to_string(&off_policy_context()).context("serialize the staged context")?;
    workspace.write_run_file(
        ExampleId(ID),
        RunFile {
            path: Path::new("agent-context.json"),
            contents: &context_json,
        },
    )?;

    let output = workspace.run(ExampleId(ID), std::iter::empty::<&str>())?;
    ensure!(
        output.status.success(),
        "{ID} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let printed = String::from_utf8_lossy(&output.stdout);
    let lines = printed.lines().collect::<Vec<_>>();
    ensure!(
        lines.len() == 2,
        "the guide promises one line per finding, got:\n{printed}"
    );
    // The verb finding precedes the flag findings on the same command.
    let verb = lines.first().copied().unwrap_or_default();
    let flag = lines.get(1).copied().unwrap_or_default();
    ensure!(
        verb.starts_with("noncanonical_verb Some(\"get\") "),
        "the verb finding must name get, got: {verb}"
    );
    ensure!(
        verb.contains("uses off-policy verb `info`; use `get`"),
        "the verb message must follow its template, got: {verb}"
    );
    ensure!(
        flag.starts_with("noncanonical_flag Some(\"--json\") "),
        "the flag finding must name --json, got: {flag}"
    );
    ensure!(
        flag.contains("declares `--format json`") && flag.contains("expose `--json`"),
        "the flag message must follow the structured-output template, got: {flag}"
    );
    Ok(())
}

/// The staged context is a real `AgentContext` document the example can parse.
#[test]
fn the_staged_context_round_trips() -> Result<()> {
    let json = serde_json::to_value(off_policy_context())?;
    let parsed: AgentContext = serde_json::from_value(json)?;
    let path = parsed
        .commands
        .first()
        .map(|command| command.path.join(" "))
        .context("the staged context declares one command")?;
    ensure!(
        path == "acme info",
        "the staged command path must be the space-joined segments, got `{path}`"
    );
    Ok(())
}
