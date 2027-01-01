//! Shared harness and JSON helpers for the per-rule level process contracts.

use std::error::Error;
use std::process::{Command, Output};

use camino::Utf8PathBuf;
use cap_std::ambient_authority;
use cap_std::fs_utf8::Dir;
use serde_json::Value;
use tempfile::TempDir;

use super::assert_one_compact_json_line;
use super::policy_levels::isolated_policy_package;

/// Result alias shared by the rule-level process contracts.
pub(super) type TestResult<T = ()> = Result<T, Box<dyn Error + Send + Sync>>;

/// Process exit status for a successful run.
pub(super) const EXIT_SUCCESS: i32 = 0;
/// Process exit status for a policy or operational failure.
pub(super) const EXIT_FAILURE: i32 = 1;
/// Process exit status for a command-line usage error.
pub(super) const EXIT_USAGE: i32 = 2;
/// Sentinel value that must never appear in a diagnostic.
pub(super) const SECRET: &str = "sentinel-process-do-not-echo-91c4";

/// Policy rules promoting the redundant exception to deny.
pub(super) const WARN_RULES: &str = r#"
[package.metadata.ortho_config.policy.rules]
"agent-native.config.redundant-exception" = "deny"
"#;
/// Policy rules downgrading the malformed exception to warn.
pub(super) const DENY_WARN_RULE: &str = r#"
[package.metadata.ortho_config.policy.rules]
"agent-native.config.malformed-exception" = "warn"
"#;
/// Policy rules suppressing the malformed exception.
pub(super) const DENY_OFF_RULE: &str = r#"
[package.metadata.ortho_config.policy.rules]
"agent-native.config.malformed-exception" = "off"
"#;

/// Runs one isolated policy check and returns its output directory and output.
pub(super) fn run(
    package: &str,
    extra_toml: &str,
    args: &[&str],
) -> TestResult<(tempfile::TempDir, Output)> {
    let isolated = isolated_policy_package(package, extra_toml)?;
    let out_dir = tempfile::tempdir()?;
    let exe = super::fixtures::cargo_orthohelp_exe()?;
    let mut command = Command::new(exe.as_str());
    command
        .current_dir(isolated.root.as_std_path())
        .env("CARGO_NET_OFFLINE", "true")
        .arg("orthohelp")
        .arg("--check-agent-native")
        .args(args)
        .arg("--out-dir")
        .arg(out_dir.path());
    let output = command.output()?;
    Ok((out_dir, output))
}

/// Reads the written policy report JSON.
pub(super) fn read_report(out_dir: &TempDir) -> TestResult<Value> {
    let serialized = open_out_dir(out_dir)?.read_to_string("policy-report.json")?;
    Ok(serde_json::from_str(&serialized)?)
}

/// Asserts the compact stdout document matches the written report.
pub(super) fn assert_report_matches_stdout(
    out_dir: &TempDir,
    output: &Output,
) -> TestResult<Value> {
    assert_one_compact_json_line(&output.stdout)?;
    let report = read_report(out_dir)?;
    let streamed: Value = serde_json::from_slice(&output.stdout)?;
    if streamed != report {
        return Err("stdout should match policy-report.json".into());
    }
    Ok(report)
}

/// Opens a temporary output directory through a capability handle.
fn open_out_dir(out_dir: &TempDir) -> TestResult<Dir> {
    let path = Utf8PathBuf::from_path_buf(out_dir.path().to_path_buf())
        .map_err(|path| format!("non-UTF-8 output path: {}", path.display()))?;
    Ok(Dir::open_ambient_dir(path, ambient_authority())?)
}

/// Reads one named file from a temporary output directory.
pub(super) fn read_output_file(out_dir: &TempDir, name: &str) -> TestResult<String> {
    Ok(open_out_dir(out_dir)?.read_to_string(name)?)
}

/// Writes one named file inside a temporary output directory.
pub(super) fn write_output_file(out_dir: &TempDir, name: &str, contents: &str) -> TestResult<()> {
    open_out_dir(out_dir)?.write(name, contents)?;
    Ok(())
}

/// Counts the entries in a temporary output directory.
pub(super) fn output_entry_count(out_dir: &TempDir) -> TestResult<usize> {
    let entries = open_out_dir(out_dir)?
        .entries()?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(entries.len())
}

/// Reads one string field from a JSON object by path without indexing.
pub(super) fn json_str<'a>(value: &'a Value, path: &[&str]) -> TestResult<&'a str> {
    let target = value_at(value, path)?;
    target
        .as_str()
        .ok_or_else(|| format!("{} should be a string", path.join(".")).into())
}

/// Reads one integer field from a JSON object by path without indexing.
pub(super) fn json_i64(value: &Value, path: &[&str]) -> TestResult<i64> {
    let target = value_at(value, path)?;
    target
        .as_i64()
        .ok_or_else(|| format!("{} should be a number", path.join(".")).into())
}

/// Walks nested JSON object fields, reporting a missing path as an error.
fn value_at<'a>(value: &'a Value, path: &[&str]) -> TestResult<&'a Value> {
    let mut current = value;
    for key in path {
        current = current
            .get(key)
            .ok_or_else(|| format!("missing JSON path {}", path.join(".")))?;
    }
    Ok(current)
}

/// Asserts the process exit status and includes stderr in the diagnostic.
pub(super) fn assert_status(output: &Output, expected: i32, context: &str) -> TestResult<()> {
    if output.status.code() != Some(expected) {
        return Err(format!(
            "{context}: expected exit {expected}, got {:?}: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(())
}

/// Fails unless `text` contains `needle`.
pub(super) fn ensure_contains(text: &str, needle: &str, context: &str) -> TestResult<()> {
    if text.contains(needle) {
        Ok(())
    } else {
        Err(format!("{context}: expected {needle:?} in {text:?}").into())
    }
}

/// Fails if `text` contains `forbidden`.
pub(super) fn ensure_excludes(text: &str, forbidden: &str, context: &str) -> TestResult<()> {
    if text.contains(forbidden) {
        Err(format!("{context}: value must not contain {forbidden:?}: {text:?}").into())
    } else {
        Ok(())
    }
}

/// Fails unless `name` is absent from the output directory.
pub(super) fn ensure_absent(out_dir: &TempDir, name: &str, context: &str) -> TestResult<()> {
    if open_out_dir(out_dir)?.exists(name) {
        Err(format!("{context}: {name} should not exist").into())
    } else {
        Ok(())
    }
}

/// Fails unless `name` exists in the output directory.
pub(super) fn ensure_present(out_dir: &TempDir, name: &str, context: &str) -> TestResult<()> {
    if open_out_dir(out_dir)?.exists(name) {
        Ok(())
    } else {
        Err(format!("{context}: {name} should exist").into())
    }
}

/// Fails unless `actual` equals `expected`.
pub(super) fn ensure_eq<T: PartialEq + std::fmt::Debug>(
    actual: &T,
    expected: &T,
    context: &str,
) -> TestResult<()> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{context}: expected {expected:?}, got {actual:?}").into())
    }
}
