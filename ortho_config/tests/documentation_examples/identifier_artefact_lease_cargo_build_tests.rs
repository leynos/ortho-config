//! A real Cargo build keeps the lease after its helper dies.
//!
//! The sibling termination regression drives a synthetic writer, which is
//! deterministic but does not exercise the process tree the fixture actually
//! starts. This module drives a real `cargo build` instead. The helper leases
//! the fixture target and hands Cargo the inherited lease as its standard
//! input; the probe project's build script announces itself and then holds the
//! build open. The parent kills the helper, and the target must stay refused
//! while Cargo is still running, then become acquirable once the recorded tree
//! is terminated.
//!
//! Cargo gives its own children — build scripts and rustc — a null standard
//! input, so the lease reaches Cargo and stops there. The refusal proves the
//! handle the real build received; the termination proves the other half.
//!
//! On Unix the helper leads its own process group and Cargo another, so
//! [`Descendants`] records and terminates the tree that survives the kill. On
//! Windows the shared Job Object wrapper owns the helper and every nested job
//! beneath it, so terminating the helper's job terminates Cargo too.

use super::identifier_artefact_e2e_support::acquire;
use super::identifier_artefact_e2e_support::locate_fixture;
#[cfg(unix)]
use super::identifier_artefact_e2e_support::{DescendantGuard, snapshot_descendants};
#[cfg(unix)]
use super::identifier_artefact_lease_support::REFUSAL_WINDOW;
use super::identifier_artefact_lease_support::{
    HEARTBEAT_FILE, HEARTBEAT_INTERVAL, HELPER_LEASE_WAIT, HELPER_STARTUP, HELPER_WORK_BOUND,
    Helper, INHERITED_LEASE_VARIABLE, REPLACEMENT_WINDOW, announced_target, required_scratch,
    required_scratch_path, wait_for_heartbeat, wait_for_marker,
};
use super::{cargo_environment, process_runner, scenario};
#[cfg(unix)]
use anyhow::ensure;
use anyhow::{Context, Result};
use cap_std::ambient_authority;
use cap_std::fs::Dir;
use serial_test::serial;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;
use tempfile::TempDir;

/// The qualified name of the ignored helper this module drives.
const NESTED_CARGO_HELPER: &str =
    "identifier_artefact_lease_cargo_build_tests::nested_cargo_helper";

/// The directory, inside the scratch space, holding the probe Cargo project.
const PROBE_PROJECT: &str = "lease-probe";

/// The environment variable naming the marker the probe build script writes.
const PROBE_MARKER_VARIABLE: &str = "LEASE_PROBE_MARKER";

/// The environment variable naming the file the build script records its PID in.
const PROBE_PID_VARIABLE: &str = "LEASE_PROBE_PID";

/// The environment variable naming the heartbeat file in the leased target.
const PROBE_HEARTBEAT_VARIABLE: &str = "LEASE_PROBE_HEARTBEAT";

/// The environment variable that selects the probe build script's phase.
///
/// Cargo re-runs a build script whose declared environment inputs changed.
/// The warm-up records one value and the measured run another, so the build
/// script re-runs without recompiling even when the target is warm.
pub(super) const PROBE_PHASE_VARIABLE: &str = "LEASE_PROBE_PHASE";

/// The phase in which the build script writes its PID and heartbeat forever.
pub(super) const PROBE_RUN_PHASE: &str = "run";

/// The phase in which the build script returns at once.
pub(super) const PROBE_WARM_PHASE: &str = "warm";

/// The marker the probe build script writes once it is running.
///
/// It lives in the scratch directory, beside the helper's own markers, so the
/// parent observes the build through the same capability handle it already
/// holds.
const PROBE_MARKER: &str = "build_started";

/// The scratch file holding the probe build script's process identifier.
///
/// A contender reads it after acquiring the lease to prove the writer that
/// produced the heartbeat has stopped, not merely stopped writing.
pub(super) const PROBE_PID: &str = "writer_pid";

/// The dedicated Cargo target directory beneath the leased target.
///
/// The probe build writes inside the leased target rather than the workspace
/// target, so the lease protects every artefact the build produces.
const PROBE_TARGET_DIRECTORY: &str = "lease-probe-target";

/// A dependency-free Cargo project whose build script holds the build open.
pub(super) const PROBE_MANIFEST: &str = concat!(
    "[package]\n",
    "name = \"lease_probe\"\n",
    "version = \"0.1.0\"\n",
    "edition = \"2021\"\n",
    "build = \"build.rs\"\n",
    "\n",
    "[workspace]\n",
);

/// The probe's lock file, so a frozen build never needs to write one.
///
/// The project has no dependencies, so the lock names only the probe itself.
const PROBE_LOCK: &str = concat!(
    "version = 4\n",
    "\n",
    "[[package]]\n",
    "name = \"lease_probe\"\n",
    "version = \"0.1.0\"\n",
);

/// Lease the target, then run a real Cargo build beneath it until killed.
///
/// Ignored so an ordinary run never starts it; the test below selects it by
/// exact name. Cargo is the direct child that receives the inherited lease, so
/// it keeps the target held for as long as it lives, even though it gives its
/// own build script and rustc a null standard input. The probe build script
/// writes a marker and then holds the build open, so the parent can interrupt
/// this process while Cargo is still running.
#[test]
#[ignore = "driven as a child process by a_real_cargo_build_keeps_the_lease_after_its_helper_dies"]
fn nested_cargo_helper() -> Result<()> {
    let scratch = required_scratch()?;
    let scratch_path = required_scratch_path()?;
    // One envelope covers discovery, the lease and the build, and stays inside
    // the parent's bound so this process's supervised Cargo reaches its own
    // deadline before the parent stops waiting.
    let deadline = scenario::deadline().min(Instant::now() + HELPER_WORK_BOUND);
    let location = locate_fixture(deadline)?;
    let target = location.target_directory().to_path_buf();
    scratch
        .write("target.txt", target.display().to_string())
        .context("announce the leased target")?;
    // A parent that wants to keep the lease through teardown passes its
    // duplicate on stdin. Otherwise the helper acquires the lease itself,
    // capped below the parent's marker window so a contended target fails with
    // the lease's own diagnostic instead of being killed mid-wait.
    let cargo = if std::env::var_os(INHERITED_LEASE_VARIABLE).is_some() {
        location.adopt_inherited(deadline, None)?
    } else {
        location.lease_within(deadline, HELPER_LEASE_WAIT, None)?
    };
    write_probe_project(&scratch, &probe_build_script())?;
    reset_heartbeat(&target)?;
    scratch
        .write("lease_held", b"held")
        .context("announce the held lease")?;
    let mut command = probe_build_command(&scratch_path, &target);
    apply_probe_environment(&mut command, &scratch_path, &target);
    command.env(PROBE_PHASE_VARIABLE, PROBE_RUN_PHASE);
    // The runner terminates Cargo at this bound. Nothing is asserted here: the
    // parent kills this process first, which is the interruption under test.
    let run = process_runner::run_with_policy_with_stdin(
        &mut command,
        process_runner::Operation("run a real Cargo build beneath the helper"),
        process_runner::Policy::build().bounded_by(HELPER_WORK_BOUND),
        cargo.inherited_lease()?,
    );
    // A parent that tore this tree down reports its own confirmed teardown.
    // Any other runner outcome stays non-fatal here, as before: the parent
    // observes the build through its markers, not this exit status. An
    // incomplete cleanup is different: the helper must exit unsuccessfully so
    // the failure is not mistaken for a clean nested run.
    if let Err(error) = run
        && process_runner::cleanup_incomplete(&error)
    {
        return Err(error);
    }
    Ok(())
}

/// A killed helper's real Cargo build keeps the lease after the helper dies.
///
/// This is the ordering the fixture build itself relies on. Cargo is the only
/// process that received the inherited handle, so it holds the target while
/// its build script runs; the parent records and terminates the tree to
/// release it.
#[test]
// Serial for the shared fixture crate's build tree and artefact lease, not for the environment.
#[serial]
fn a_real_cargo_build_keeps_the_lease_after_its_helper_dies() -> Result<()> {
    let scratch = TempDir::new().context("create the helper scratch directory")?;
    let scratch_directory = Dir::open_ambient_dir(scratch.path(), ambient_authority())
        .context("open the helper scratch directory")?;
    let mut helper = Helper::spawn_for(NESTED_CARGO_HELPER, scratch.path())?;
    wait_for_marker(
        &mut helper,
        &scratch_directory,
        "lease_held",
        HELPER_STARTUP,
    )?;
    let target = announced_target(&scratch_directory)?;
    // Waiting for the build script's own marker proves the build is running,
    // rather than merely that the helper has announced its lease.
    wait_for_marker(
        &mut helper,
        &scratch_directory,
        PROBE_MARKER,
        HELPER_STARTUP,
    )?;
    // A marker alone says the script started; two beats say it is writing to
    // the leased target, which is the access the lease has to exclude.
    let target_directory =
        Dir::open_ambient_dir(&target, ambient_authority()).context("open the leased target")?;
    wait_for_heartbeat(&mut helper, &target_directory, 2, HELPER_STARTUP)?;

    #[cfg(unix)]
    let descendants = DescendantGuard::new(snapshot_descendants(helper.pid()?)?);
    helper.kill_alone()?;
    let mut observation = BuildObservation {
        target,
        #[cfg(unix)]
        descendants,
    };
    observation.assert_real_build_was_removed()
}

/// Write the dependency-free probe project the real build compiles.
///
/// `build_script` is the complete `build.rs` source, so a caller can warm the
/// target with a trivial script and then replace it with the heartbeat writer.
pub(super) fn write_probe_project(scratch: &Dir, build_script: &str) -> Result<()> {
    scratch
        .create_dir_all(PROBE_PROJECT)
        .context("create the probe Cargo project")?;
    let project = scratch
        .open_dir(PROBE_PROJECT)
        .context("open the probe Cargo project")?;
    project
        .write("Cargo.toml", PROBE_MANIFEST)
        .context("write the probe manifest")?;
    project
        .write("Cargo.lock", PROBE_LOCK)
        .context("write the probe lock file")?;
    project
        .write("build.rs", build_script)
        .context("write the probe build script")?;
    project
        .create_dir_all("src")
        .context("create the probe source directory")?;
    project
        .write("src/lib.rs", "")
        .context("write the probe library")?;
    Ok(())
}

/// The probe build script: announce the build, then write a heartbeat forever.
///
/// The PID and marker are written before the first beat, so a parent never
/// mistakes a stale heartbeat for this build's progress. The loop is what
/// keeps Cargo and its build script alive until the runner's deadline or the
/// supervisor's teardown kills them; each beat is an unbuffered append inside
/// the leased target, so a reader sees a size that only grows while the writer
/// is alive.
pub(super) fn probe_build_script() -> String {
    format!(
        concat!(
            "fn main() {{\n",
            "    use std::io::Write as _;\n",
            "    println!(\"cargo:rerun-if-env-changed={phase}\");\n",
            "    if std::env::var(\"{phase}\").as_deref() != Ok(\"{run}\") {{\n",
            "        return;\n",
            "    }}\n",
            "    let marker = std::env::var(\"{marker}\")\n",
            "        .expect(\"the parent should name the marker path\");\n",
            "    let pid_file = std::env::var(\"{pid}\")\n",
            "        .expect(\"the parent should name the PID file\");\n",
            "    let heartbeat_path = std::env::var(\"{heartbeat}\")\n",
            "        .expect(\"the parent should name the heartbeat file\");\n",
            "    std::fs::write(&pid_file, std::process::id().to_string())\n",
            "        .expect(\"record the build script PID\");\n",
            "    std::fs::write(&marker, b\"building\").expect(\"write the build marker\");\n",
            "    let mut heartbeat = std::fs::OpenOptions::new()\n",
            "        .create(true)\n",
            "        .append(true)\n",
            "        .open(&heartbeat_path)\n",
            "        .expect(\"open the leased target's heartbeat\");\n",
            "    loop {{\n",
            "        heartbeat\n",
            "            .write_all(b\".\")\n",
            "            .expect(\"append to the leased target's heartbeat\");\n",
            "        std::thread::sleep(std::time::Duration::from_millis({beat}));\n",
            "    }}\n",
            "}}\n",
        ),
        phase = PROBE_PHASE_VARIABLE,
        run = PROBE_RUN_PHASE,
        marker = PROBE_MARKER_VARIABLE,
        pid = PROBE_PID_VARIABLE,
        heartbeat = PROBE_HEARTBEAT_VARIABLE,
        beat = HEARTBEAT_INTERVAL.as_millis(),
    )
}

/// Remove any heartbeat left by an earlier run in the leased target.
///
/// The file is shared state across runs, so a stale heartbeat could satisfy a
/// readiness wait before this run's writer exists. The lease is held when this
/// runs, so no other writer can recreate it concurrently.
pub(super) fn reset_heartbeat(target: &Path) -> Result<()> {
    let target_directory =
        Dir::open_ambient_dir(target, ambient_authority()).context("open the leased target")?;
    match target_directory.remove_file(HEARTBEAT_FILE) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).context("remove the leased target's stale heartbeat"),
    }
}

/// The `cargo build` command for the probe project.
///
/// The dedicated target directory lives beneath the leased target, so the
/// build's artefacts are inside the directory the lease protects.
pub(super) fn probe_build_command(scratch_path: &Path, target: &Path) -> Command {
    let mut command = Command::new("cargo");
    // Frozen before `apply`, so a reader of this file sees offline mode set
    // ahead of the call it cannot follow (Concordat NC-007). The probe has no
    // dependencies and carries its own lock file, so nothing is fetched.
    command.arg("--frozen");
    cargo_environment::CargoEnvironment::build().apply(&mut command);
    command
        .arg("build")
        .arg("--target-dir")
        .arg(target.join(PROBE_TARGET_DIRECTORY))
        .current_dir(scratch_path.join(PROBE_PROJECT));
    command
}

/// Point the probe build script at its scratch markers and target heartbeat.
pub(super) fn apply_probe_environment(command: &mut Command, scratch_path: &Path, target: &Path) {
    command
        .env(PROBE_MARKER_VARIABLE, scratch_path.join(PROBE_MARKER))
        .env(PROBE_PID_VARIABLE, scratch_path.join(PROBE_PID))
        .env(PROBE_HEARTBEAT_VARIABLE, target.join(HEARTBEAT_FILE));
}

/// What the parent still holds once the real-build helper has been killed.
struct BuildObservation {
    /// The leased target, for replacement acquisitions.
    target: PathBuf,
    /// The helper's descendants, recorded before it was killed.
    #[cfg(unix)]
    descendants: DescendantGuard,
}

impl BuildObservation {
    /// Cargo must keep the lease until the recorded tree is terminated.
    ///
    /// Unlike the synthetic writer, the orphan here is Cargo itself: it is the
    /// process that received the inherited handle, and the build script beneath
    /// it never did. The refusal therefore proves the real inherited lease, not
    /// a writer the test started by hand.
    #[cfg(unix)]
    fn assert_real_build_was_removed(&mut self) -> Result<()> {
        ensure!(
            !self.descendants.is_empty(),
            "the snapshot should record the Cargo build the helper started",
        );
        let _refusal = acquire(&self.target, Instant::now() + REFUSAL_WINDOW)
            .err()
            .context(
                "a replacement acquired the target while the orphaned Cargo build still held \
                 its inherited lease",
            )?;
        self.descendants.terminate()?;
        let _replacement = acquire(&self.target, Instant::now() + REPLACEMENT_WINDOW).context(
            "the target should be acquirable once the orphaned Cargo build is terminated",
        )?;
        Ok(())
    }

    /// Terminating the helper's job must kill Cargo and free the target.
    #[cfg(not(unix))]
    fn assert_real_build_was_removed(&mut self) -> Result<()> {
        // The shared Job Object wrapper terminates the whole hierarchy,
        // including the nested job Cargo leads, when the helper is killed.
        let _replacement = acquire(&self.target, Instant::now() + REPLACEMENT_WINDOW)
            .context("terminating the helper's job object should release the inherited lease")?;
        Ok(())
    }
}
