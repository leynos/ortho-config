//! Wire assertions for the declared structured-output block.
//!
//! Declared here rather than inside `fixtures` because only the
//! structured-output end-to-end target reads this metadata; the other targets
//! that include the shared harness would otherwise carry these helpers as dead
//! code.
//!
//! Every expectation is a literal rather than a value derived from the fixture,
//! so the assertions pin the wire spelling a consumer depends on. Three
//! commands are covered because the interesting cases are the differences
//! between them: `greet` declares a capability, `audit` explicitly refuses one,
//! and `version` says nothing at all.

use serde_json::{Value, json};

use super::wire_assertions::command_by_leaf;

type TestError = Box<dyn std::error::Error + Send + Sync>;

/// The output block `nested-fixture greet` declares, as it appears on the wire.
fn expected_greet_output() -> Value {
    json!({
        "supports_json": true,
        "stdout": "data",
        "stderr_diagnostics": true,
        "exit_classes": [
            {"name": "success", "meaning": "The greeting was printed"},
            {"name": "usage", "meaning": "The invocation was invalid"},
            {
                "name": "external_tool_failure",
                "meaning": "A tool the greeting depends on failed"
            }
        ],
        "exit_codes": {
            "0": {"class": "success"},
            "2": {"class": "usage"},
            "5": {"class": "external_tool_failure"}
        }
    })
}

/// The output block `nested-fixture admin grant-access` declares.
///
/// Deliberately different from `greet`: code 5 maps to a different class and
/// one declared class has no mapping, so a bridge that leaked declarations
/// between siblings or required complete coverage would be caught here.
fn expected_grant_access_output() -> Value {
    json!({
        "exit_classes": [
            {
                "name": "authorization_failure",
                "meaning": "The principal was not authorized"
            },
            {
                "name": "partial_grant",
                "meaning": "Only some requested permissions were granted"
            }
        ],
        "exit_codes": {
            "5": {"class": "authorization_failure"}
        }
    })
}

/// Selects how a document exposes one command.
#[derive(Clone, Copy)]
pub(crate) enum DocumentShape {
    /// Agent-context document: a `commands` array keyed by the path leaf.
    AgentContext,
    /// Localized IR document: nested `subcommands` keyed by `app_name`.
    LocalizedIr,
}

/// Names one command and the document layout that exposes it.
#[derive(Clone, Copy)]
struct CommandRef<'a> {
    /// Document layout the command is read from.
    shape: DocumentShape,
    /// Full command path; the last segment is the leaf for agent context.
    path: &'a [&'a str],
}

/// Requires `document` to carry both fixture commands' declared blocks.
///
/// Sibling declarations are independent: the numeric map and class list
/// `grant-access` declares must be its own, not ones inherited from `greet`.
pub(crate) fn assert_fixture_outputs(
    document: &Value,
    origin: &str,
    shape: DocumentShape,
) -> Result<(), TestError> {
    let greet = CommandRef {
        shape,
        path: &["greet"],
    };
    assert_output_block(document, origin, greet, &expected_greet_output())?;
    let grant_access = CommandRef {
        shape,
        path: &["admin", "grant-access"],
    };
    assert_output_block(
        document,
        origin,
        grant_access,
        &expected_grant_access_output(),
    )
}

/// Requires `document` to carry the declared output block for `command`.
fn assert_output_block(
    document: &Value,
    origin: &str,
    command: CommandRef<'_>,
    declared: &Value,
) -> Result<(), TestError> {
    let found = find_command(document, command).map_err(|error| format!("{origin}: {error}"))?;
    assert_declared_output(found, origin, &command.path.join(" "), declared)
}

/// Finds `command` in `document` using the document's command layout.
fn find_command<'a>(document: &'a Value, command: CommandRef<'_>) -> Result<&'a Value, TestError> {
    match command.shape {
        DocumentShape::AgentContext => {
            let leaf = command
                .path
                .last()
                .ok_or("a command path should not be empty")?;
            command_by_leaf(document, leaf)
        }
        DocumentShape::LocalizedIr => ir_command(document, command.path),
    }
}

/// Finds an IR command by descending `subcommands` and matching `app_name`.
fn ir_command<'a>(document: &'a Value, path: &[&str]) -> Result<&'a Value, TestError> {
    let mut current = document;
    for segment in path {
        current = current
            .get("subcommands")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("IR command {segment:?} has no subcommands array"))?
            .iter()
            .find(|command| command.get("app_name").and_then(Value::as_str) == Some(*segment))
            .ok_or_else(|| format!("IR command {segment:?} is missing"))?;
    }
    Ok(current)
}

/// Requires `command` to carry `declared` as its output block.
fn assert_declared_output(
    command: &Value,
    origin: &str,
    subject: &str,
    declared: &Value,
) -> Result<(), TestError> {
    let output = command
        .get("output")
        .ok_or_else(|| format!("{origin}: {subject} carries no output block"))?;
    if *output == *declared {
        Ok(())
    } else {
        Err(format!("{origin}: {subject} output should be {declared}, got {output}").into())
    }
}

/// Requires `document` to keep `audit`'s explicit refusal as a declared block.
///
/// A refusal and a silence are both "no JSON here" to a careless reader, so the
/// assertion checks that the block exists and says `false`, rather than only
/// checking that nothing claims `true`.
pub(crate) fn assert_audit_refusal(document: &Value, origin: &str) -> Result<(), TestError> {
    let audit = command_by_leaf(document, "audit").map_err(|error| format!("{origin}: {error}"))?;
    let output = audit
        .get("output")
        .ok_or_else(|| format!("{origin}: audit declares a refusal, so a block should exist"))?;

    if output.get("supports_json").and_then(Value::as_bool) != Some(false) {
        return Err(
            format!("{origin}: audit should declare supports_json false, got {output}").into(),
        );
    }
    if output.get("stdout").and_then(Value::as_str) != Some("summary") {
        return Err(
            format!("{origin}: audit should declare a summary stdout, got {output}").into(),
        );
    }
    Ok(())
}

/// Requires `document` to leave `version` with no output block at all.
///
/// Absence is the point: a bridge that defaulted an undeclared command to
/// `supports_json: false` would make silence indistinguishable from refusal.
pub(crate) fn assert_version_silence(document: &Value, origin: &str) -> Result<(), TestError> {
    let version =
        command_by_leaf(document, "version").map_err(|error| format!("{origin}: {error}"))?;

    version.get("output").map_or_else(
        || Ok(()),
        |invented| Err(format!("{origin}: version declared nothing, got {invented}").into()),
    )
}
