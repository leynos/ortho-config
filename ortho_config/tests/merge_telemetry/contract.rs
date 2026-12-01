//! Lifecycle, ordering, privacy, and process-backed `CsvEnv` contracts.
//!
//! Every case here asserts the shape of the telemetry that `CsvEnv::data`
//! emits, not only a single event: one attempt followed by exactly one
//! terminal event. The process cases run in a child with a cleared
//! environment, because `CsvEnv::raw()` reads the whole process environment.

use super::capture_support::capture;
use super::merge_telemetry_assertions::{assert_bounded_and_redacted, assert_csv_env_lifecycle};
use super::{
    COLLISION_CHILD_SENTINEL, COLLISION_PARENT_SENTINEL, COLLISION_PROBE_MARKER, NESTING_INPUT_KEY,
    NESTING_INPUT_VALUE, NESTING_PROBE_MARKER, PARSER_VALUE_SENTINEL,
};
use anyhow::{Context, Result};
use figment::Provider;
use ortho_config::{CsvEnv, MapEnv, ScanEnvSource};
use std::ffi::OsString;
use std::io::Write;
use std::process::{Command, Output};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use test_helpers::process::run_with_deadline;

/// Upper bound for one probe run, including descendant cleanup.
const PROBE_DEADLINE: Duration = Duration::from_secs(300);

/// Opt-in marker a parent sets before a probe may read the process environment.
///
/// Ignored tests can be started directly. Without this guard a direct run
/// would inspect whatever ambient variables the invoking shell had, and a
/// failure diagnostic could echo one.
const PROBE_ALLOW_VARIABLE: &str = "ORTHO_TELEMETRY_PROCESS_PROBE";

/// An injected source that records whether `scan()` was ever reached.
#[derive(Debug, Default)]
struct CountingScanSource {
    /// Number of `scan()` calls observed before the provider returned.
    scans: AtomicUsize,
}

impl ScanEnvSource for CountingScanSource {
    fn scan(&self) -> Vec<(OsString, OsString)> {
        self.scans.fetch_add(1, Ordering::SeqCst);
        vec![(OsString::from("HOST"), OsString::from("localhost"))]
    }
}

/// Run one ignored probe in a child with an exact environment.
///
/// `env_clear` plus per-variable `Command::env` keeps the whole process
/// environment out of the probe, and the shared runner bounds the run and
/// cleans up its descendants.
fn run_probe(probe: &str, variables: &[(&str, &str)]) -> Result<Output> {
    run_probe_with_opt_in(probe, variables, true)
}

/// Run one ignored probe, optionally withholding the opt-in marker.
fn run_probe_with_opt_in(
    probe: &str,
    variables: &[(&str, &str)],
    is_opted_in: bool,
) -> Result<Output> {
    let executable = std::env::current_exe().context("locate the integration-test executable")?;
    let mut command = Command::new(executable);
    command
        .args(["--ignored", "--exact", "--show-output", probe])
        .env_clear();
    // Windows cannot start a process without its system root.
    if let Some(system_root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", system_root);
    }
    if is_opted_in {
        command.env(PROBE_ALLOW_VARIABLE, "1");
    }
    for (name, value) in variables {
        command.env(name, value);
    }
    run_with_deadline(command, PROBE_DEADLINE, probe)
}

/// Report whether the parent opted this process into a probe run.
fn is_probe_allowed() -> bool {
    std::env::var_os(PROBE_ALLOW_VARIABLE).is_some()
}

/// An injected success emits exactly the attempt and success events.
#[test]
fn injected_success_emits_the_full_lifecycle() {
    let source = Arc::new(
        MapEnv::new()
            .with_var("HOST", "localhost")
            .with_var("UNRELATED_SECRET_KEY", "secret-injected-value"),
    );
    let events = capture(|| {
        let result = CsvEnv::raw().with_source(source).data();
        assert!(
            result.is_ok(),
            "an injected layer should collect: {result:?}"
        );
    });

    assert_csv_env_lifecycle(&events, "injected", "success", "none");
    assert_bounded_and_redacted(&events);
}

/// The opaque rejection happens before the caller's source is scanned.
#[test]
fn opaque_rejection_precedes_scanning() {
    let source = Arc::new(CountingScanSource::default());
    let mut returned_error = String::new();
    let events = capture(|| {
        let result = CsvEnv::raw()
            .map(|key| key.into())
            .with_source(source.clone())
            .data();
        let error = result.expect_err("an injected opaque transform must fail");
        returned_error = error.to_string();
    });

    assert_csv_env_lifecycle(&events, "injected", "failure", "opaque_key_transform");
    assert_bounded_and_redacted(&events);
    assert_eq!(
        returned_error, "CsvEnv cannot use an injected ScanEnvSource after map or filter_map",
        "the complete rejection message must reach the caller"
    );
    assert_eq!(
        source.scans.load(Ordering::SeqCst),
        0,
        "rejecting an opaque transform must happen before the source is scanned"
    );
}

/// No captured field may carry the returned error text.
///
/// A fixed sentinel list cannot cover an unknown error string, so check the
/// exact text the caller received; this catches a regression that places the
/// error in an otherwise allowed field.
#[test]
fn returned_error_text_never_becomes_an_event_field() {
    let mut returned_error = String::new();
    let events = capture(|| {
        let result = CsvEnv::raw()
            .map(|key| key.into())
            .with_source(Arc::new(MapEnv::new().with_var("HOST", "localhost")))
            .data();
        returned_error = result
            .expect_err("an injected opaque transform must fail")
            .to_string();
    });

    assert!(
        !returned_error.is_empty(),
        "the rejection message must be observable for this check"
    );
    for event in &events {
        for (name, value) in event.fields() {
            assert!(
                !value.contains(&returned_error),
                "field `{name}` must not carry the returned error text: {value}"
            );
        }
    }
}

/// A process-backed opaque transform is a success, not an opaque rejection.
///
/// `KeyTransform::Opaque` only gates injected scans. A process-backed provider
/// with the same state reads Figment's own iterator, so the layer loads and the
/// terminal event must be `success` with the fixed `none` category.
#[test]
#[ignore = "run by the process-backed telemetry contract"]
fn process_csv_env_opaque_probe() {
    if !is_probe_allowed() {
        return;
    }
    let events = capture(|| {
        let result = CsvEnv::raw().map(|key| key.into()).data();
        assert!(
            result.is_ok(),
            "the controlled process variables must load: {result:?}"
        );
    });
    assert_csv_env_lifecycle(&events, "process", "success", "none");
    assert_bounded_and_redacted(&events);

    writeln!(std::io::stdout().lock(), "{NESTING_PROBE_MARKER}")
        .expect("write process-backed opaque-transform probe marker");
}

/// A process-backed opaque transform that fails is labelled by its cause.
///
/// This is the discriminating case for the original defect. The provider holds
/// an opaque transform, so a state-based classifier reports
/// `opaque_key_transform`; the actual failure is a scalar/object collision, so
/// the cause-based classifier must report `invalid_nesting`.
#[test]
#[ignore = "run by the process-backed telemetry contract"]
fn process_csv_env_collision_probe() {
    if !is_probe_allowed() {
        return;
    }
    let events = capture(|| {
        let result = CsvEnv::raw().map(|key| key.into()).split("__").data();
        let error = result.expect_err("a scalar parent and an object child must collide");
        let conflicting_key = COLLISION_PARENT_SENTINEL.to_ascii_lowercase();
        assert_eq!(
            error.to_string(),
            format!("environment key `{conflicting_key}` conflicts: found object and string"),
            "the complete collision diagnostic must reach the caller"
        );
        assert_eq!(
            error.path,
            vec![conflicting_key],
            "the structured path must name the conflicting key"
        );
    });
    assert_csv_env_lifecycle(&events, "process", "failure", "invalid_nesting");
    assert_bounded_and_redacted(&events);

    writeln!(std::io::stdout().lock(), "{COLLISION_PROBE_MARKER}")
        .expect("write process-backed collision probe marker");
}

/// Parent-side check that the collision probe ran in isolation.
#[test]
fn process_opaque_transform_reports_success_and_collision() {
    let output = run_probe(
        "contract::process_csv_env_opaque_probe",
        &[(NESTING_INPUT_KEY, NESTING_INPUT_VALUE)],
    )
    .expect("run the process-backed opaque-transform probe");
    let child_stdout = String::from_utf8_lossy(&output.stdout);
    let child_stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "process-backed opaque-transform probe failed: {child_stdout}\n{child_stderr}"
    );
    assert!(
        child_stdout.contains(NESTING_PROBE_MARKER),
        "process-backed opaque-transform probe did not execute: {child_stdout}"
    );

    let collision = run_probe(
        "contract::process_csv_env_collision_probe",
        &[
            (COLLISION_PARENT_SENTINEL, PARSER_VALUE_SENTINEL),
            (COLLISION_CHILD_SENTINEL, PARSER_VALUE_SENTINEL),
        ],
    )
    .expect("run the process-backed collision probe");
    let collision_stdout = String::from_utf8_lossy(&collision.stdout);
    let collision_stderr = String::from_utf8_lossy(&collision.stderr);
    assert!(
        collision.status.success(),
        "process-backed collision probe failed: {collision_stdout}\n{collision_stderr}"
    );
    assert!(
        collision_stdout.contains(COLLISION_PROBE_MARKER),
        "process-backed collision probe did not execute: {collision_stdout}"
    );

    // A direct run of an ignored probe must not inspect the ambient
    // environment, so it emits no marker when the opt-in is absent.
    let unguarded = run_probe_with_opt_in(
        "contract::process_csv_env_opaque_probe",
        &[(NESTING_INPUT_KEY, NESTING_INPUT_VALUE)],
        false,
    )
    .expect("run the unmarked probe");
    let unguarded_stdout = String::from_utf8_lossy(&unguarded.stdout);
    assert!(
        unguarded.status.success(),
        "the unmarked probe must exit successfully without reading the environment"
    );
    assert!(
        !unguarded_stdout.contains(NESTING_PROBE_MARKER),
        "the unmarked probe must not run: {unguarded_stdout}"
    );
}
