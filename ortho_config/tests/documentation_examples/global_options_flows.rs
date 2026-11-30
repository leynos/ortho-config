//! Run-time contract for the global option glossary example.
//!
//! The flow writes the `agent-context.json` the guide's example reads, runs the
//! compiled fence body, and checks the finding it publishes. It lives apart
//! from [`super::guide_flows`] to keep each module within the repository's size
//! limit.

use anyhow::{Context, Result, ensure};
use ortho_config::serde_json::{self, Value};
use ortho_config::{
    AgentCommand, AgentContext, AgentInput, InteractionMode, MutationEffect, RendererContract,
};
use std::path::Path;

use crate::workspace::{ExampleId, ExampleWorkspace, RunFile};

/// The global option checker turns a legacy spelling into the finding the guide
/// publishes.
///
/// The fixture declares one near miss and one conforming option, so the run
/// proves both that the rule fires and that it stays silent where the guide says
/// it should.
pub(super) fn assert_global_options_check_flow(workspace: &mut ExampleWorkspace) -> Result<()> {
    const ID: &str = "guide-check-global-options";
    let mut context = AgentContext::new("demo");
    context.commands.push(AgentCommand {
        path: vec!["demo".to_owned()],
        summary: None,
        canonical_verb: None,
        inputs: vec![
            AgentInput {
                name: "no_emoji".to_owned(),
                long: Some("no-emoji".to_owned()),
                value_type: Some("bool".to_owned()),
                required: false,
                default: None,
                enum_values: Vec::new(),
            },
            AgentInput {
                name: "quiet".to_owned(),
                long: Some("quiet".to_owned()),
                value_type: Some("bool".to_owned()),
                required: false,
                default: None,
                enum_values: Vec::new(),
            },
        ],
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
    let context_json = serde_json::to_string(&context)?;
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
    let printed: Value = serde_json::from_slice(&output.stdout).context("parse printed report")?;
    let findings = printed
        .get("results")
        .and_then(Value::as_array)
        .context("the printed report should carry a results array")?;
    ensure!(
        findings.len() == 1,
        "the fixture declares one near miss, got {findings:#?}"
    );
    let finding = findings.first().context("one finding was asserted")?;
    ensure!(
        finding.get("replacement").and_then(Value::as_str) == Some("--emoji auto|always|never"),
        "the finding should name the canonical emoji usage: {finding:#?}"
    );
    ensure!(
        finding.get("code").and_then(Value::as_str) == Some("global_option_near_miss"),
        "the finding should be a near miss: {finding:#?}"
    );
    Ok(())
}
