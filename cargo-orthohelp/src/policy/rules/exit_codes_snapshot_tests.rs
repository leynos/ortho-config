//! Snapshot locks for the exit-code coverage report.
//!
//! Each enforcement mode's whole report is serialized and locked, so a reworded
//! remedy, a changed identifier, or a summary that drifts from the results is
//! caught together.

use insta::assert_snapshot;
use ortho_config::AgentContext;
use rstest::rstest;

use super::exit_codes::check_exit_codes;
use super::exit_codes_tests::{command_with_output, taxonomy};
use crate::policy::PolicyMode;

/// A command with a complete taxonomy beside a legacy class list and a
/// command with no block.
fn snapshot_context() -> AgentContext {
    let mut context = AgentContext::new("exit-code-snapshot");
    context.commands.push(command_with_output(
        &["covered"],
        Some(taxonomy(
            &[("success", "ok"), ("usage", "bad")],
            &[(0, "success"), (2, "usage")],
        )),
    ));
    context.commands.push(command_with_output(
        &["legacy"],
        Some(taxonomy(&[("success", "ok"), ("failure", "failed")], &[])),
    ));
    context
        .commands
        .push(command_with_output(&["silent"], None));
    context
}

/// Each enforcement mode's whole report is locked as a snapshot.
#[rstest]
#[case::off(PolicyMode::Off)]
#[case::warn(PolicyMode::Warn)]
#[case::deny(PolicyMode::Deny)]
fn exit_code_report_snapshots_lock_each_mode(#[case] mode: PolicyMode) {
    let report = check_exit_codes(&snapshot_context(), mode);
    let json = serde_json::to_string_pretty(&report).expect("serialize the exit-code report");
    assert_snapshot!(format!("exit_code_report__{mode}"), json);
}
