//! The exact-exception predicate and the helpers it shares.
//!
//! The monotonic exception property (`INV-exception`) cannot distinguish a
//! checker that ignores an exception's scope or kind, because ignoring them
//! only suppresses more. This predicate states the discriminating half — an
//! exception suppresses what it names and nothing else — and the control tests
//! pass their mutants to it.

use proptest::prelude::*;

use ortho_config::AgentContext;

use super::global_options_generators::Checker;
use crate::policy::PolicyMode;

/// `INV-exception`, exactly: covering exceptions suppress everything, and a
/// wrong kind, a prefix, or another scope suppresses nothing.
///
/// The monotonic property cannot distinguish a checker that ignores scope or
/// kind, because ignoring them only suppresses more. This predicate states the
/// discriminating half: an exception must suppress what it names and nothing
/// else.
pub fn check_exception_suppresses_exactly(
    checker: Checker,
    context: &AgentContext,
) -> Result<(), TestCaseError> {
    let plain = checker(context, PolicyMode::Deny);
    if plain.results.is_empty() {
        // Nothing to suppress, so the claim holds vacuously. Reachability is
        // measured by the fixed-seed sample, not by rejecting here: a `reject`
        // would count as a global reject and abort the property run.
        return Ok(());
    }

    let covering: Vec<_> = plain
        .results
        .iter()
        .map(|finding| {
            let name = format!("--{}", spelling_of(&finding.message));
            let path = command_of(&finding.message);
            wire_exception("flag", &name, Some(&path))
        })
        .collect();
    let mut covered = context.clone();
    covered.policy.exceptions.extend(covering);
    prop_assert!(
        checker(&covered, PolicyMode::Deny).results.is_empty(),
        "covering exceptions must suppress every finding"
    );

    for wrong in [
        wire_exception("verb", "--no-emoji", None),
        wire_exception("flag", "--no", None),
        wire_exception("flag", "--no-emoji", Some("demo elsewhere")),
    ] {
        let mut with_wrong = context.clone();
        with_wrong.policy.exceptions.push(wrong);
        prop_assert_eq!(
            checker(&with_wrong, PolicyMode::Deny).results.len(),
            plain.results.len(),
            "an exception for a different kind, prefix, or scope must suppress nothing"
        );
    }
    Ok(())
}

/// Returns the command path a finding names.
fn command_of(message: &str) -> String {
    message.split('`').nth(1).unwrap_or_default().to_owned()
}

/// Returns the spelling a finding names, without its dashes.
fn spelling_of(message: &str) -> String {
    message
        .split("declares `--")
        .nth(1)
        .and_then(|rest| rest.split('`').next())
        .unwrap_or_default()
        .to_owned()
}

/// Builds one wire exception with the supplied shape.
fn wire_exception(
    kind: &str,
    name: &str,
    command_path: Option<&str>,
) -> ortho_config::agent_context::PolicyException {
    ortho_config::agent_context::PolicyException {
        kind: kind.to_owned(),
        name: name.to_owned(),
        command_path: command_path.map(str::to_owned),
    }
}
