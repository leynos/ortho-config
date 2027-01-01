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
pub(crate) fn expected_greet_output() -> Value {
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
pub(crate) fn expected_grant_access_output() -> Value {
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

/// Requires `document` to carry exactly the declared `greet` output block.
pub(crate) fn assert_greet_output(document: &Value, origin: &str) -> Result<(), TestError> {
    let greet = command_by_leaf(document, "greet").map_err(|error| format!("{origin}: {error}"))?;
    let output = greet
        .get("output")
        .ok_or_else(|| format!("{origin}: greet command carries no output block"))?;
    let declared = expected_greet_output();
    if *output == declared {
        Ok(())
    } else {
        Err(format!("{origin}: greet output should be {declared}, got {output}").into())
    }
}

/// Requires localized IR `document` to carry the declared `greet` block.
///
/// The IR nests commands under `subcommands` keyed by `app_name`, so the
/// lookup differs from the agent-context `commands`/`path` shape while the
/// expected block itself is the same JSON.
pub(crate) fn assert_ir_greet_output(document: &Value, origin: &str) -> Result<(), TestError> {
    let greet = ir_command(document, &["greet"]).map_err(|error| format!("{origin}: {error}"))?;
    let output = greet
        .get("output")
        .ok_or_else(|| format!("{origin}: IR greet carries no output block"))?;
    let declared = expected_greet_output();
    if *output == declared {
        Ok(())
    } else {
        Err(format!("{origin}: IR greet output should be {declared}, got {output}").into())
    }
}

/// Requires localized IR `document` to carry the declared `grant-access` block.
pub(crate) fn assert_ir_grant_access_output(
    document: &Value,
    origin: &str,
) -> Result<(), TestError> {
    let command = ir_command(document, &["admin", "grant-access"])
        .map_err(|error| format!("{origin}: {error}"))?;
    let output = command
        .get("output")
        .ok_or_else(|| format!("{origin}: IR grant-access carries no output block"))?;
    let declared = expected_grant_access_output();
    if *output == declared {
        Ok(())
    } else {
        Err(format!("{origin}: IR grant-access output should be {declared}, got {output}").into())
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

/// Requires `document` to carry exactly the declared `grant-access` block.
///
/// Sibling declarations are independent: the numeric map and class list here
/// must be the ones grant-access declared, not ones inherited from `greet`.
pub(crate) fn assert_grant_access_output(document: &Value, origin: &str) -> Result<(), TestError> {
    let command =
        command_by_leaf(document, "grant-access").map_err(|error| format!("{origin}: {error}"))?;
    let output = command
        .get("output")
        .ok_or_else(|| format!("{origin}: grant-access command carries no output block"))?;
    let declared = expected_grant_access_output();
    if *output == declared {
        Ok(())
    } else {
        Err(format!("{origin}: grant-access output should be {declared}, got {output}").into())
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
