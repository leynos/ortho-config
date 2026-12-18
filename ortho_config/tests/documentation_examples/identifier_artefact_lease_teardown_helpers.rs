//! Helpers and child tests for the identifier-artefact lease teardown work.
//!
//! The report publisher, the readiness readers, the acknowledgement wait, the
//! probe warm-up, and the ignored child tests live here so the parent
//! regression module stays within the length cap. The child tests are still
//! selected by their qualified names, which now include this module.

use super::super::{process_runner, scenario};
use super::{REPORT_FILE, REPORT_PARTIAL};
use crate::identifier_artefact_e2e_support::{is_lease_busy, lease, locate_fixture};
use crate::identifier_artefact_lease_cargo_build_tests::{
    PROBE_PHASE_VARIABLE, PROBE_PID, PROBE_RUN_PHASE, PROBE_WARM_PHASE, apply_probe_environment,
    probe_build_command, probe_build_script, reset_heartbeat, write_probe_project,
};
use crate::identifier_artefact_lease_support::{
    HELPER_WORK_BOUND, POLL_INTERVAL, announced_target, heartbeat_after, heartbeat_length,
    required_scratch, required_scratch_path,
};
use crate::process_liveness::process_is_active;
use anyhow::{Context, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use std::path::Path;
use std::time::{Duration, Instant};

/// Ten heartbeat periods; an unchanged length after this window is evidence.
const SAMPLE_WINDOW: Duration = Duration::from_millis(500);

/// How long the measured build may run before the runner kills it.
const DEADLINE_CAP: Duration = Duration::from_secs(30);

/// How long warming the probe target may take.
const WARMUP_BOUND: Duration = Duration::from_secs(300);

/// How long a helper holds its report open for the parent's acknowledgement.
const ACK_WINDOW: Duration = Duration::from_secs(60);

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

/// The contender's samples around its successful lease acquisition.
struct ContentionSamples {
    /// How long the contender waited before the lease became available.
    lease_wait: Duration,
    /// Whether the writer was alive when the contender first tried.
    writer_alive_before_wait: bool,
    /// The heartbeat length when the contender first tried.
    heartbeat_before_wait: u64,
    /// Whether the writer was alive immediately before the successful attempt.
    writer_alive_before_acquire: bool,
    /// The heartbeat length immediately before the successful attempt.
    heartbeat_before_acquire: u64,
    /// Whether the writer was alive after the acquisition returned.
    writer_alive_at_acquire: bool,
    /// The heartbeat length after the acquisition returned.
    heartbeat_at_acquire: u64,
    /// The heartbeat length after the settling window.
    heartbeat_after_window: u64,
}

impl ContentionSamples {
    /// Render the report the parent reads.
    fn report(&self) -> String {
        format!(
            concat!(
                "lease_wait_ms={}\n",
                "writer_alive_before_wait={}\n",
                "heartbeat_before_wait={}\n",
                "writer_alive_before_acquire={}\n",
                "heartbeat_before_acquire={}\n",
                "writer_alive_at_acquire={}\n",
                "heartbeat_at_acquire={}\n",
                "heartbeat_after_window={}\n",
            ),
            self.lease_wait.as_millis(),
            self.writer_alive_before_wait,
            self.heartbeat_before_wait,
            self.writer_alive_before_acquire,
            self.heartbeat_before_acquire,
            self.writer_alive_at_acquire,
            self.heartbeat_at_acquire,
            self.heartbeat_after_window,
        )
    }
}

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
    // Observe a real refusal first, then publish readiness and retry until
    // the probe releases the lease. A parent that waits for `waiting`
    // therefore knows this process actually attempted the held lease; time
    // spent descheduled before the first attempt cannot satisfy the
    // contention check.
    let mut heartbeat_before_wait = 0;
    let mut writer_alive_before_wait = false;
    let mut heartbeat_before_acquire;
    let mut writer_alive_before_acquire;
    let mut started = Instant::now();
    let mut first_attempt = true;
    let _cargo = loop {
        // Sample immediately before the attempt. The successful attempt's
        // samples therefore show whether the writer was already gone when the
        // lease first became acquirable, narrowing the post-acquisition gap
        // to one acquisition call.
        writer_alive_before_acquire = read_writer_liveness(&scratch)?;
        heartbeat_before_acquire = heartbeat_length(&target_directory)?;
        match location
            .clone()
            .lease_within(deadline, Duration::ZERO, None)
        {
            Ok(cargo) => break cargo,
            Err(error) => {
                ensure!(
                    is_lease_busy(&error),
                    "the contender's lease attempt failed before contention: {error:#}",
                );
                if first_attempt {
                    writer_alive_before_wait = read_writer_liveness(&scratch)?;
                    heartbeat_before_wait = heartbeat_length(&target_directory)?;
                    started = Instant::now();
                    scratch
                        .write("waiting", b"waiting")
                        .context("announce the lease wait")?;
                    first_attempt = false;
                }
                ensure!(
                    Instant::now() < deadline,
                    "the target lease stayed held through the helper's envelope: {error:#}",
                );
                std::thread::sleep(POLL_INTERVAL);
            }
        }
    };
    ensure!(
        !first_attempt,
        "the contender acquired the lease without observing a refusal; the probe was not holding it",
    );
    let lease_wait = started.elapsed();
    // The lease is exclusively this process's now. Whatever the previous
    // holder left writing must already have stopped: the supervisor-tree
    // teardown ran before the inherited handle closed.
    let heartbeat_at_acquire = heartbeat_length(&target_directory)?;
    let writer_alive_at_acquire = read_writer_liveness(&scratch)?;
    scratch
        .write("acquired", lease_wait.as_millis().to_string())
        .context("announce the acquired lease")?;
    let heartbeat_after_window = heartbeat_after(&target_directory, SAMPLE_WINDOW)?;
    let samples = ContentionSamples {
        lease_wait,
        writer_alive_before_wait,
        heartbeat_before_wait,
        writer_alive_before_acquire,
        heartbeat_before_acquire,
        writer_alive_at_acquire,
        heartbeat_at_acquire,
        heartbeat_after_window,
    };
    publish_report(&scratch, &samples.report())?;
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
    // The runner's own deadline kill is the behaviour under test, so this
    // helper needs no shared fixture target and takes no cross-process lease.
    // A private target whose lifetime is this process keeps two test processes
    // from contending for the one shared target lease, which would otherwise
    // fail here with a lease diagnostic instead of exercising the runner.
    let target = scratch_path.join("deadline-probe-target");
    Dir::create_ambient_dir_all(&target, ambient_authority())
        .context("create the deadline probe target")?;
    scratch
        .write("target.txt", target.display().to_string())
        .context("announce the probe target")?;
    write_probe_project(&scratch, &probe_build_script())?;
    reset_heartbeat(&target)?;
    warm_probe_target(&scratch_path, &target, deadline)?;
    scratch
        .write("lease_held", b"held")
        .context("announce the held lease")?;
    let mut command = probe_build_command(&scratch_path, &target);
    apply_probe_environment(&mut command, &scratch_path, &target);
    command.env(PROBE_PHASE_VARIABLE, PROBE_RUN_PHASE);
    let build_cap = DEADLINE_CAP.min(scenario::remaining(deadline)?);
    let run = process_runner::run_with_policy(
        &mut command,
        process_runner::Operation("run a probe build past its short deadline"),
        process_runner::Policy::build().bounded_by(build_cap),
    );
    let error = run
        .err()
        .context("the runner should stop a build that never exits")?;
    ensure!(
        process_runner::deadline_exceeded(&error),
        "the runner should report its deadline kill rather than another failure:\n{error:#}",
    );
    ensure!(
        !process_runner::cleanup_incomplete(&error),
        "the runner should confirm cleanup before its deadline error is accepted:\n{error:#}",
    );
    let target_directory =
        Dir::open_ambient_dir(&target, ambient_authority()).context("open the leased target")?;
    let writer_pid = read_writer_pid(&scratch)?;
    let writer_alive = process_is_active(writer_pid)?;
    let heartbeat_before = heartbeat_length(&target_directory)?;
    ensure!(
        heartbeat_before > 0,
        "the deadline should interrupt a writer that had already written a heartbeat",
    );
    let heartbeat_after_sample = heartbeat_after(&target_directory, SAMPLE_WINDOW)?;
    publish_report(
        &scratch,
        &format!(
            concat!(
                "writer_alive={}\n",
                "heartbeat_before={}\n",
                "heartbeat_after={}\n",
            ),
            writer_alive, heartbeat_before, heartbeat_after_sample,
        ),
    )?;
    wait_for_acknowledgement(&scratch)?;
    Ok(())
}

/// Acquire the announced private-target lease, recording the wait.
///
/// The first refused attempt records `waiting`, so the parent drops the
/// fixture only after the contender is queued. A successful acquisition sooner
/// than that is an error because the test would not have exercised contention.
fn acquire_private_lease(
    scratch: &Dir,
    target: &Path,
    deadline: Instant,
) -> Result<(lease::TargetLease, Duration)> {
    let mut started: Option<Instant> = None;
    loop {
        match lease::acquire(target, Instant::now()) {
            Ok(acquired) => {
                let queued_at = started.context(concat!(
                    "the contender acquired the private lease without ",
                    "observing it held",
                ))?;
                return Ok((acquired, queued_at.elapsed()));
            }
            Err(error) if is_lease_busy(&error) => {
                wait_while_private_lease_busy(scratch, deadline, &mut started, &error)?;
            }
            Err(error) => return Err(error).context("acquire the private target lease"),
        }
    }
}

/// Announce the first refused attempt, then wait or report the expired budget.
fn wait_while_private_lease_busy(
    scratch: &Dir,
    deadline: Instant,
    started: &mut Option<Instant>,
    error: &anyhow::Error,
) -> Result<()> {
    if started.is_none() {
        *started = Some(Instant::now());
        scratch
            .write("waiting", b"waiting")
            .context("announce the private lease wait")?;
    }
    ensure!(
        Instant::now() < deadline,
        "the private target lease stayed held through the helper envelope: {error:#}",
    );
    std::thread::sleep(POLL_INTERVAL);
    Ok(())
}

/// Wait for the announced private target, then report the writer state.
///
/// Ignored so an ordinary run never starts it; the drop regression selects it
/// by exact name. It reports `waiting` only after its first lease attempt is
/// refused, contending on the target the parent names in the scratch
/// directory, and reports whether the recorded writer was still active at the
/// moment it acquired the lease.
#[test]
#[ignore = "driven as a child process by the drop regression"]
fn private_lease_contender() -> Result<()> {
    let scratch = required_scratch()?;
    let deadline = scenario::deadline().min(Instant::now() + HELPER_WORK_BOUND);
    let target = announced_target(&scratch)?;
    let (_lease, lease_wait) = acquire_private_lease(&scratch, &target, deadline)?;
    let writer_alive_at_acquire = read_writer_liveness(&scratch)?;
    publish_report(
        &scratch,
        &format!(
            "lease_wait_ms={lease_wait_ms}\nwriter_alive_at_acquire={writer_alive_at_acquire}\n",
            lease_wait_ms = lease_wait.as_millis(),
        ),
    )?;
    wait_for_acknowledgement(&scratch)?;
    Ok(())
}

/// Wait to be killed so a fixture can force an unconfirmed teardown.
#[test]
#[ignore = "executed as a passive helper by the failed-teardown regression"]
pub(super) fn passive_helper() {
    std::thread::sleep(std::time::Duration::from_secs(60));
}
