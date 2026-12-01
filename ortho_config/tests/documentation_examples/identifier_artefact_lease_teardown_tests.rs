//! A helper's teardown must stop its nested writer before the lease is freed.
//!
//! The lease inherited by a nested Cargo build keeps the target refused while
//! Cargo lives, but the build script that writes to the target does not hold
//! that handle. Killing the helper alone would therefore leave the build
//! writing after Cargo exits and the lease closes, and a replacement process
//! could acquire the target and clean it underneath the writer. These
//! regressions drive a real Cargo build and prove the shared supervisor-tree
//! teardown closes that window on both entry points:
//!
//! - [`tearing_down_a_wedged_helper_stops_the_writer_before_the_lease_is_reacquired`]
//!   forces a parent's `await_exit` bound to expire while a contender is
//!   blocked on the lease, then proves the contender acquires a quiet target.
//! - [`the_runner_deadline_kill_stops_the_writer_before_the_helper_reports`]
//!   proves the runner's own deadline kill still removes the whole build tree
//!   without waiting for the helper to die first.
//!
//! Each case is gated to platforms with confirmed tree ownership: Windows and
//! Unix targets that provide non-reaping root observation.

use super::identifier_artefact_e2e_support::locate_fixture;
use super::identifier_artefact_lease_cargo_build_tests::{
    PROBE_PHASE_VARIABLE, PROBE_PID, PROBE_RUN_PHASE, PROBE_WARM_PHASE, apply_probe_environment,
    probe_build_command, probe_build_script, reset_heartbeat, write_probe_project,
};
use super::identifier_artefact_lease_support::{
    ConfirmedTeardown, HELPER_DEADLINE, HELPER_LEASE_WAIT, HELPER_STARTUP, HELPER_WORK_BOUND,
    Helper, POLL_INTERVAL, announced_target, heartbeat_after, heartbeat_length, report_field,
    required_scratch, required_scratch_path, wait_for_heartbeat, wait_for_marker,
};
use super::process_liveness::process_is_active;
use super::{process_runner, scenario};
use anyhow::{Context, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use serial_test::serial;
use std::path::Path;
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// The qualified name of the ignored real-Cargo probe helper.
const NESTED_CARGO_HELPER: &str =
    "identifier_artefact_lease_cargo_build_tests::nested_cargo_helper";

/// The qualified name of the ignored contender helper.
const LEASE_CONTENDER: &str = "identifier_artefact_lease_teardown_tests::lease_contender";

/// The qualified name of the ignored deadline-probe helper.
const DEADLINE_PROBE_HELPER: &str =
    "identifier_artefact_lease_teardown_tests::deadline_probe_helper";

/// How long the parent watches the contender before tearing the probe down.
///
/// The probe still holds the lease during this window, so the contender cannot
/// have acquired it; the window makes the assertion meaningful rather than a
/// snapshot taken before the contender tried at all.
const CONTENTION_WINDOW: Duration = Duration::from_millis(500);

/// How long a reader waits after acquiring the lease before its second sample.
///
/// Ten heartbeat periods: a writer that somehow survived would append at least
/// ten more bytes in this window, so an unchanged length is evidence, not luck.
const SAMPLE_WINDOW: Duration = Duration::from_millis(500);

/// How long the deadline probe's runner allows before killing Cargo.
///
/// The helper warms the dedicated target first, so the measured run only has
/// to rebuild the build script and re-run it. The cap is still well above that
/// work so a loaded host does not turn the case into a cold-compile timeout.
const DEADLINE_CAP: Duration = Duration::from_secs(30);

/// How long warming the probe target may take.
const WARMUP_BOUND: Duration = Duration::from_secs(300);

/// How long the parent waits for a report from a helper it is driving.
///
/// The helper's own envelope is [`HELPER_WORK_BOUND`] (600 s). Within that it
/// may spend up to [`WARMUP_BOUND`] on the warm build, [`DEADLINE_CAP`] on the
/// measured deadline, and [`HELPER_LEASE_WAIT`] on the lease; the parent must
/// not tear down a helper that is still inside its permitted work.
const REPORT_WINDOW: Duration = Duration::from_secs(600);

/// The final name a helper publishes its report under.
const REPORT_FILE: &str = "report.txt";

/// The temporary name a report is written under before it is published.
const REPORT_PARTIAL: &str = "report.partial";

/// How long a helper holds its report open for the parent's acknowledgement.
const ACK_WINDOW: Duration = Duration::from_secs(60);

/// Wait for the lease, then prove the writer stopped before acquisition.
///
/// Ignored so an ordinary run never starts it; the regression below selects it
/// by exact name. It reports `waiting` before attempting the lease so the
/// parent knows the contender is contending, and it holds the lease until the
/// parent acknowledges the report.
#[test]
#[ignore = "driven as a child process by the lease-teardown regression"]
fn lease_contender() -> Result<()> {
    let scratch = required_scratch()?;
    let deadline = scenario::deadline().min(Instant::now() + HELPER_WORK_BOUND);
    let location = locate_fixture(deadline)?;
    let target = announced_target(&scratch)?;
    let target_directory =
        Dir::open_ambient_dir(&target, ambient_authority()).context("open the leased target")?;
    scratch
        .write("waiting", b"waiting")
        .context("announce the lease wait")?;
    let started = Instant::now();
    let _cargo = location.lease_within(deadline, HELPER_LEASE_WAIT, None)?;
    let lease_wait = started.elapsed();
    // The lease is exclusively this process's now. Whatever the previous
    // holder left writing must already have stopped: the supervisor-tree
    // teardown ran before the inherited handle closed.
    let heartbeat_at_acquire = heartbeat_length(&target_directory);
    let writer_alive_at_acquire = read_writer_liveness(&scratch)?;
    scratch
        .write("acquired", lease_wait.as_millis().to_string())
        .context("announce the acquired lease")?;
    let heartbeat_after_window = heartbeat_after(&target_directory, SAMPLE_WINDOW);
    publish_report(
        &scratch,
        &format!(
            "lease_wait_ms={}\nwriter_alive_at_acquire={writer_alive_at_acquire}\n\
             heartbeat_at_acquire={heartbeat_at_acquire}\n\
             heartbeat_after_window={heartbeat_after_window}\n",
            lease_wait.as_millis(),
        ),
    )?;
    wait_for_acknowledgement(&scratch)?;
    Ok(())
}

/// Run a real Cargo build past a short runner deadline, then report.
///
/// Ignored so an ordinary run never starts it. The runner's deadline kill is
/// the supervisor here, and the helper asserts its typed deadline error before
/// sampling the heartbeat. It waits for the parent's acknowledgement after
/// writing the report, so the parent can observe that the helper was still
/// running when the report appeared.
#[test]
#[ignore = "driven as a child process by the deadline-teardown regression"]
fn deadline_probe_helper() -> Result<()> {
    let scratch = required_scratch()?;
    let scratch_path = required_scratch_path()?;
    let deadline = scenario::deadline().min(Instant::now() + HELPER_WORK_BOUND);
    let location = locate_fixture(deadline)?;
    let target = location.target_directory().to_path_buf();
    scratch
        .write("target.txt", target.display().to_string())
        .context("announce the leased target")?;
    let cargo = location.lease_within(deadline, HELPER_LEASE_WAIT, None)?;
    write_probe_project(&scratch, &probe_build_script())?;
    reset_heartbeat(&target)?;
    warm_probe_target(&scratch_path, &target, deadline)?;
    scratch
        .write("lease_held", b"held")
        .context("announce the held lease")?;
    let mut command = probe_build_command(&scratch_path, &target);
    apply_probe_environment(&mut command, &scratch_path, &target);
    command.env(PROBE_PHASE_VARIABLE, PROBE_RUN_PHASE);
    let run = process_runner::run_with_policy_with_stdin(
        &mut command,
        process_runner::Operation("run a probe build past its short deadline"),
        process_runner::Policy::build().bounded_by(DEADLINE_CAP),
        cargo.inherited_lease()?,
    );
    let error = run
        .err()
        .context("the runner should stop a build that never exits")?;
    ensure!(
        process_runner::deadline_exceeded(&error),
        "the runner should report its deadline kill rather than another failure:\n{error:#}",
    );
    let target_directory =
        Dir::open_ambient_dir(&target, ambient_authority()).context("open the leased target")?;
    let writer_pid = read_writer_pid(&scratch)?;
    let writer_alive = process_is_active(writer_pid)?;
    let heartbeat_before = heartbeat_length(&target_directory);
    let heartbeat_after_sample = heartbeat_after(&target_directory, SAMPLE_WINDOW);
    publish_report(
        &scratch,
        &format!(
            "writer_alive={writer_alive}\nheartbeat_before={heartbeat_before}\n\
             heartbeat_after={heartbeat_after_sample}\n",
        ),
    )?;
    wait_for_acknowledgement(&scratch)?;
    Ok(())
}

/// Publish a complete report under its final name.
///
/// `Dir::write` creates the file before writing its contents, so a reader could
/// observe an empty `report.txt`. Writing under a temporary name and renaming
/// it publishes the finished report in one step.
fn publish_report(scratch: &Dir, contents: &str) -> Result<()> {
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
fn warm_probe_target(scratch_path: &Path, target: &Path, deadline: Instant) -> Result<()> {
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
fn read_writer_pid(scratch: &Dir) -> Result<u32> {
    scratch
        .read_to_string(PROBE_PID)
        .context("read the probe build script PID")?
        .trim()
        .parse()
        .context("parse the probe build script PID")
}

/// Whether the writer that produced the heartbeat can still run.
fn read_writer_liveness(scratch: &Dir) -> Result<bool> {
    process_is_active(read_writer_pid(scratch)?).context("probe the writer's liveness")
}

/// Hold the lease until the parent acknowledges the report.
fn wait_for_acknowledgement(scratch: &Dir) -> Result<()> {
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

/// A parent's expired wait must stop the writer before the lease is reacquired.
#[test]
// Serial for the shared fixture crate's build tree and artefact lease, not for the environment.
#[serial]
fn tearing_down_a_wedged_helper_stops_the_writer_before_the_lease_is_reacquired() -> Result<()> {
    let scratch = TempDir::new().context("create the teardown scratch directory")?;
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the teardown scratch directory")?;
    let mut probe = Helper::spawn_for(NESTED_CARGO_HELPER, scratch.path())?;
    wait_for_marker(&mut probe, &scratch_directory, "lease_held", HELPER_STARTUP)?;
    let target = announced_target(&scratch_directory)?;
    let target_directory =
        Dir::open_ambient_dir(&target, ambient_authority()).context("open the leased target")?;
    wait_for_heartbeat(&mut probe, &target_directory, 2, HELPER_STARTUP)?;

    let mut contender = Helper::spawn_for(LEASE_CONTENDER, scratch.path())?;
    wait_for_marker(
        &mut contender,
        &scratch_directory,
        "waiting",
        HELPER_STARTUP,
    )?;
    // The probe still holds the lease, so the contender cannot have acquired
    // it, and the writer is still able to write.
    std::thread::sleep(CONTENTION_WINDOW);
    ensure!(
        !scratch_directory.exists("acquired"),
        "the contender acquired the target while the probe still held its lease",
    );
    let before = heartbeat_length(&target_directory);
    ensure!(
        heartbeat_after(&target_directory, CONTENTION_WINDOW) > before,
        "the probe's writer should still be writing while the probe holds the lease",
    );

    // A zero bound forces the timeout path, which runs the supervisor-tree
    // teardown before returning.
    let error = probe
        .await_exit(Duration::ZERO)
        .err()
        .context("a zero-limit wait should report a timeout")?;
    let teardown = error
        .downcast_ref::<ConfirmedTeardown>()
        .context("the timeout should carry a confirmed teardown report")?;
    #[cfg(unix)]
    ensure!(
        teardown.0.survivors().is_empty(),
        "a confirmed teardown reports no survivors: {}",
        teardown.0,
    );
    #[cfg(unix)]
    ensure!(
        teardown.0.signalled_groups().len() >= 2,
        "teardown signals the nested Cargo group and the probe group: {}",
        teardown.0,
    );
    #[cfg(windows)]
    ensure!(
        teardown.0.active_processes() == 0,
        "the outer job should have no active processes after teardown: {}",
        teardown.0,
    );

    // The target becomes acquirable only after the inherited lease closes.
    wait_for_marker(
        &mut contender,
        &scratch_directory,
        REPORT_FILE,
        REPORT_WINDOW,
    )?;
    let report = scratch_directory
        .read_to_string(REPORT_FILE)
        .context("read the contender's report")?;
    ensure!(
        report_field(&report, "writer_alive_at_acquire")? == "false",
        "the contender found the writer still alive at acquisition:\n{report}",
    );
    let acquired_heartbeat = report_field(&report, "heartbeat_at_acquire")?
        .parse::<u64>()
        .context("parse the contender's first heartbeat sample")?;
    let settled_heartbeat = report_field(&report, "heartbeat_after_window")?
        .parse::<u64>()
        .context("parse the contender's second heartbeat sample")?;
    ensure!(
        acquired_heartbeat == settled_heartbeat,
        "the heartbeat kept growing after the lease was reacquired: \
         {acquired_heartbeat} then {settled_heartbeat}",
    );

    scratch_directory
        .write("ack", b"ack")
        .context("acknowledge the contender's report")?;
    let status = contender
        .await_exit(HELPER_DEADLINE)
        .context("the contender did not exit after its report was acknowledged")?;
    ensure!(
        status.success(),
        "the contender failed with {status:?}; its scratch directory is {}",
        scratch.path().display(),
    );
    Ok(())
}

/// The runner's deadline kill must remove the build tree before it reports.
#[test]
// Serial for the shared fixture crate's build tree and artefact lease, not for the environment.
#[serial]
fn the_runner_deadline_kill_stops_the_writer_before_the_helper_reports() -> Result<()> {
    let scratch = TempDir::new().context("create the deadline scratch directory")?;
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the deadline scratch directory")?;
    let mut helper = Helper::spawn_for(DEADLINE_PROBE_HELPER, scratch.path())?;
    // The helper waits for our acknowledgement after writing the report, so
    // the marker also proves the helper was still running when it appeared.
    wait_for_marker(&mut helper, &scratch_directory, REPORT_FILE, REPORT_WINDOW)?;
    ensure!(
        helper.try_status()?.is_none(),
        "the helper should still be running when its report appears",
    );
    let report = scratch_directory
        .read_to_string(REPORT_FILE)
        .context("read the deadline helper's report")?;
    ensure!(
        report_field(&report, "writer_alive")? == "false",
        "the runner's deadline kill left the writer alive:\n{report}",
    );
    let heartbeat_before = report_field(&report, "heartbeat_before")?
        .parse::<u64>()
        .context("parse the helper's first heartbeat sample")?;
    let heartbeat_after_sample = report_field(&report, "heartbeat_after")?
        .parse::<u64>()
        .context("parse the helper's second heartbeat sample")?;
    ensure!(
        heartbeat_before == heartbeat_after_sample,
        "the heartbeat kept growing after the runner's deadline kill: \
         {heartbeat_before} then {heartbeat_after_sample}",
    );

    scratch_directory
        .write("ack", b"ack")
        .context("acknowledge the deadline helper's report")?;
    let status = helper
        .await_exit(HELPER_DEADLINE)
        .context("the deadline helper did not exit after its report was acknowledged")?;
    ensure!(
        status.success(),
        "the deadline helper failed with {status:?}; its scratch directory is {}",
        scratch.path().display(),
    );
    Ok(())
}
