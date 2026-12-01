//! Helpers shared by the identifier-artefact lease teardown regressions.
//!
//! The report publisher, the readiness readers, the acknowledgement wait and
//! the probe warm-up live here so the regression module stays within the
//! length cap. The ignored child tests stay in that module because their
//! qualified names select them by exact name.

use super::super::{process_runner, scenario};
use super::{ACK_WINDOW, REPORT_FILE, REPORT_PARTIAL, WARMUP_BOUND};
use crate::identifier_artefact_lease_cargo_build_tests::{
    PROBE_PHASE_VARIABLE, PROBE_PID, PROBE_WARM_PHASE, apply_probe_environment, probe_build_command,
};
use crate::identifier_artefact_lease_support::POLL_INTERVAL;
use crate::process_liveness::process_is_active;
use anyhow::{Context, Result, ensure};
use cap_std::fs::Dir;
use std::path::Path;
use std::time::Instant;

/// Publish a complete report under its final name.
///
/// `Dir::write` creates the file before writing its contents, so a reader could
/// observe an empty `report.txt`. Writing under a temporary name and renaming
/// it publishes the finished report in one step.
pub(super) fn publish_report(scratch: &Dir, contents: &str) -> Result<()> {
    scratch
        .write(REPORT_PARTIAL, contents)
        .context("write the helper report")?;
    scratch
        .rename(REPORT_PARTIAL, scratch, REPORT_FILE)
        .context("publish the helper report")?;
    Ok(())
}

/// Warm the probe target with the build script in its warm phase.
///
/// The script compiles once here and returns at once. The measured run then
/// changes only the phase environment variable, which the script declared
/// with `cargo:rerun-if-env-changed`, so Cargo re-runs the already-compiled
/// script without a compiler invocation inside the short deadline.
pub(super) fn warm_probe_target(
    scratch_path: &Path,
    target: &Path,
    deadline: Instant,
) -> Result<()> {
    let mut command = probe_build_command(scratch_path, target);
    apply_probe_environment(&mut command, scratch_path, target);
    command.env(PROBE_PHASE_VARIABLE, PROBE_WARM_PHASE);
    let remaining = scenario::remaining(deadline)?.min(WARMUP_BOUND);
    let output = process_runner::run_with_policy(
        &mut command,
        process_runner::Operation("warm the probe Cargo target"),
        process_runner::Policy::build().bounded_by(remaining),
    )?;
    ensure!(
        output.status.success(),
        "warming the probe target failed: {}",
        String::from_utf8_lossy(&output.stderr),
    );
    Ok(())
}

/// The PID the probe build script recorded in the scratch directory.
pub(super) fn read_writer_pid(scratch: &Dir) -> Result<u32> {
    scratch
        .read_to_string(PROBE_PID)
        .context("read the probe build script PID")?
        .trim()
        .parse()
        .context("parse the probe build script PID")
}

/// Whether the writer that produced the heartbeat can still run.
pub(super) fn read_writer_liveness(scratch: &Dir) -> Result<bool> {
    process_is_active(read_writer_pid(scratch)?).context("probe the writer's liveness")
}

/// Hold the lease until the parent acknowledges the report.
pub(super) fn wait_for_acknowledgement(scratch: &Dir) -> Result<()> {
    let deadline = Instant::now() + ACK_WINDOW;
    while !scratch.exists("ack") {
        ensure!(
            Instant::now() < deadline,
            "the parent did not acknowledge the report within {ACK_WINDOW:?}",
        );
        std::thread::sleep(POLL_INTERVAL);
    }
    Ok(())
}
