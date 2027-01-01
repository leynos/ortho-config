//! Shared harness and JSON helpers for the per-rule level process contracts.

use std::error::Error;
use std::process::{Command, Output};

use camino::{Utf8Path, Utf8PathBuf};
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

/// Workspace fixture whose policy table configures warn mode.
pub(super) const WARN_FIXTURE: &str = "orthohelp_policy_warn_fixture";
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
/// Policy rules suppressing the redundant exception in the warn fixture.
pub(super) const REDUNDANT_OFF_RULE: &str = r#"
[package.metadata.ortho_config.policy.rules]
"agent-native.config.redundant-exception" = "off"
"#;

/// One expected substring in a text surface such as stderr.
pub(super) struct TextNeedle<'a> {
    /// Text expected to be present.
    pub(super) text: &'a str,
    /// Human-readable expectation used in the failure diagnostic.
    pub(super) expectation: &'a str,
}

/// One forbidden substring in a text surface such as stderr.
pub(super) struct TextForbidden<'a> {
    /// Text that must not be present.
    pub(super) text: &'a str,
    /// Human-readable expectation used in the failure diagnostic.
    pub(super) expectation: &'a str,
}

/// One required or forbidden output-directory entry.
#[derive(Debug, Clone, Copy)]
pub(super) enum EntryPresence {
    /// The entry must exist.
    Present,
    /// The entry must not exist.
    Absent,
}

/// A borrowed actual value and its expectation text.
#[derive(Debug)]
pub(super) struct Expected<'a, T> {
    /// Actual value under test.
    pub(super) actual: &'a T,
    /// Human-readable context for a mismatch.
    pub(super) expectation: &'a str,
}

impl<T> Clone for Expected<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Expected<'_, T> {}

/// Isolated package case run by [`run_case`] and [`run_combined_case`].
#[derive(Debug, Clone, Copy)]
pub(super) struct PolicyCase<'a> {
    /// Fixture package name.
    pub(super) package: &'a str,
    /// Extra TOML appended to the fixture manifest.
    pub(super) extra_toml: &'a str,
    /// Arguments after `--check-agent-native`.
    pub(super) args: &'a [&'a str],
}

impl<'a> PolicyCase<'a> {
    /// Builds one case from its primitive parts.
    pub(super) const fn new(package: &'a str, extra_toml: &'a str, args: &'a [&'a str]) -> Self {
        Self {
            package,
            extra_toml,
            args,
        }
    }
}

/// Runs one isolated policy check and returns its output directory and output.
pub(super) fn run_case(case: PolicyCase<'_>) -> TestResult<(tempfile::TempDir, Output)> {
    let isolated = isolated_policy_package(case.package, case.extra_toml)?;
    run_in_isolated(&isolated.root, case.args, None)
}

/// Runs one isolated check that may build a bridge in the shared target.
pub(super) fn run_combined_case(case: PolicyCase<'_>) -> TestResult<(tempfile::TempDir, Output)> {
    let isolated = isolated_policy_package(case.package, case.extra_toml)?;
    let target = workspace_target_dir()?;
    run_in_isolated(&isolated.root, case.args, Some(target.as_str()))
}

/// Runs `cargo-orthohelp` inside one isolated package root.
fn run_in_isolated(
    root: &Utf8Path,
    args: &[&str],
    target_dir: Option<&str>,
) -> TestResult<(tempfile::TempDir, Output)> {
    let out_dir = tempfile::tempdir()?;
    let exe = super::fixtures::cargo_orthohelp_exe()?;
    let mut command = Command::new(exe.as_str());
    command
        .current_dir(root.as_std_path())
        .env("CARGO_NET_OFFLINE", "true")
        .arg("orthohelp")
        .arg("--check-agent-native")
        .args(args)
        .arg("--out-dir")
        .arg(out_dir.path());
    if let Some(target) = target_dir {
        command.env("CARGO_TARGET_DIR", target);
    }
    let output = command.output()?;
    Ok((out_dir, output))
}

/// Discovers the workspace Cargo target directory for warm nested builds.
fn workspace_target_dir() -> TestResult<Utf8PathBuf> {
    let workspace = super::fixtures::workspace_root()?;
    let output = Command::new("cargo")
        .args(["metadata", "--offline", "--no-deps", "--format-version=1"])
        .current_dir(workspace.as_str())
        .env("CARGO_NET_OFFLINE", "true")
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)?;
    let target = metadata
        .get("target_directory")
        .and_then(Value::as_str)
        .ok_or("cargo metadata omitted target_directory")?;
    Utf8PathBuf::from_path_buf(target.into())
        .map_err(|path| format!("non-UTF-8 target path: {}", path.display()).into())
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
pub(super) fn assert_status(output: &Output, expected: i32, expectation: &str) -> TestResult<()> {
    if output.status.code() != Some(expected) {
        return Err(format!(
            "{expectation}: expected exit {expected}, got {:?}: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(())
}

/// Fails unless stderr contains every required needle and none of the
/// forbidden text.
pub(super) fn ensure_stderr(
    output: &Output,
    required: &[TextNeedle<'_>],
    forbidden: &[TextForbidden<'_>],
) -> TestResult<()> {
    let stderr = String::from_utf8_lossy(&output.stderr);
    for needle in required {
        ensure_contains(&stderr, needle)?;
    }
    for banned in forbidden {
        ensure_excludes(&stderr, banned)?;
    }
    Ok(())
}

/// Fails unless `stderr` contains one required needle.
fn ensure_contains(stderr: &str, needle: &TextNeedle<'_>) -> TestResult<()> {
    if stderr.contains(needle.text) {
        Ok(())
    } else {
        Err(format!(
            "{}: expected {:?} in {:?}",
            needle.expectation, needle.text, stderr
        )
        .into())
    }
}

/// Fails if `stderr` contains one forbidden substring.
fn ensure_excludes(stderr: &str, forbidden: &TextForbidden<'_>) -> TestResult<()> {
    if stderr.contains(forbidden.text) {
        Err(format!(
            "{}: value must not contain {:?}: {:?}",
            forbidden.expectation, forbidden.text, stderr
        )
        .into())
    } else {
        Ok(())
    }
}

/// Fails unless the named output entry has the expected presence.
pub(super) fn ensure_entry(
    out_dir: &TempDir,
    name: &str,
    presence: EntryPresence,
) -> TestResult<()> {
    let exists = open_out_dir(out_dir)?.exists(name);
    let satisfied = match presence {
        EntryPresence::Present => exists,
        EntryPresence::Absent => !exists,
    };
    if satisfied {
        Ok(())
    } else {
        Err(format!("{name}: unexpected {presence:?} state in output directory").into())
    }
}

/// Fails unless the actual value equals the expected value.
pub(super) fn ensure_eq<T: PartialEq + std::fmt::Debug>(
    actual: Expected<'_, T>,
    expected: &T,
) -> TestResult<()> {
    if actual.actual == expected {
        Ok(())
    } else {
        Err(format!(
            "{}: expected {:?}, got {:?}",
            actual.expectation, expected, actual.actual
        )
        .into())
    }
}
