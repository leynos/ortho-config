//! Drop-time regression for the transferred contention lease.
//!
//! This case extends the transfer tests with the failure path that only the
//! contention regression's `Helper::drop` can reach: the source handle is
//! closed, the drop-time teardown cannot confirm the tree, and the transferred
//! duplicate must stay held after the helper has been dropped.

use super::super::spawn;
use super::check_exclusion;
use crate::identifier_artefact_lease_support::{
    HELPER_STARTUP, Helper, TeardownLeaks, required_scratch, required_scratch_path, wait_for_marker,
};
use anyhow::{Context, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use std::time::Instant;
use tempfile::TempDir;

/// The qualified name of the ignored drop-time assertion helper.
const DROP_LEASE_HELPER: &str =
    "identifier_artefact_e2e_support::lease::transfer::tests::drop_tests::transfer_drop_helper";

/// Marker the child writes after proving the transferred lease is held.
const DROP_COMPLETION_MARKER: &str = "drop-assertions-complete";

/// Child half: force a failed drop and assert the transferred lease stays held.
///
/// Ignored so an ordinary run never starts it; the test below selects it by
/// exact name. The deliberate leak belongs to this process, so the parent can
/// remove the scratch directory once this process has exited and the operating
/// system has closed every handle.
#[test]
#[ignore = "driven by dropping_a_transferred_lease_after_a_failed_teardown_keeps_it_held"]
fn transfer_drop_helper() -> Result<()> {
    let scratch_path = required_scratch_path()?;
    let scratch = required_scratch()?;
    let target = scratch_path.join("target");
    let deadline = Instant::now() + HELPER_STARTUP;
    scratch.write("interrupt", b"")?;
    let (mut helper, receiver) = spawn(
        "identifier_artefact_e2e_support::lease::transfer::tests::transfer_helper",
        &scratch_path,
    )?;
    receiver.retain(&mut helper, &scratch, deadline)?;
    wait_for_marker(
        &mut helper,
        &scratch,
        "source-closed",
        deadline.saturating_duration_since(Instant::now()),
    )?;
    // Unix reaps the root first, which leaves the drop backstop unable to
    // confirm the tree. On Windows the Job Object's own kill would drain the
    // job and confirm it before the drop, so terminate only the root process
    // outside the job; the supervisor then cannot suspend an exited root, and
    // the drop backstop takes the unconfirmed path.
    #[cfg(unix)]
    helper.kill_alone()?;
    #[cfg(windows)]
    terminate_root_alone(helper.pid()?)?;
    let leaks = TeardownLeaks::new();
    helper.report_leaks_to(leaks.clone());
    drop(helper);
    ensure!(
        leaks.count() == 1,
        "an unconfirmed dropped helper must record one leaked handle: {}",
        leaks.count()
    );
    check_exclusion(&target)?;
    scratch.write(DROP_COMPLETION_MARKER, b"")?;
    Ok(())
}

/// A failed drop after the source handle closed keeps the duplicate held.
///
/// The contention regression relies on `Helper::drop` rather than
/// `Helper::finish`. The helper's source handle is gone before the drop, so
/// only the helper's `HelperHandles` keeps the target held. Forcing the
/// drop-time teardown to fail proves the drop backstop leaks the transferred
/// duplicate instead of releasing it with the rest of the handles.
///
/// The assertion runs in a child process because a deliberate leak lives until
/// that process exits. The parent owns the scratch directory and removes it
/// after the child is gone, so the leaked handle cannot keep the leased target
/// open and block deletion on Windows. The parent also requires the child's
/// completion marker, because an `--exact` filter that matches no test makes
/// libtest exit successfully with zero tests run.
#[test]
fn dropping_a_transferred_lease_after_a_failed_teardown_keeps_it_held() -> Result<()> {
    run_drop_helper(DROP_LEASE_HELPER)
}

/// A non-matching exact name must be reported, not treated as a pass.
#[test]
fn a_drop_helper_that_runs_no_tests_is_refused() -> Result<()> {
    let error = run_drop_helper(
        "identifier_artefact_e2e_support::lease::transfer::tests::drop_tests::missing_drop_helper",
    )
    .err()
    .context("a helper name that matches no test should be refused")?;
    ensure!(
        format!("{error:#}").contains("without completing its assertions"),
        "the zero-test result should name the missing completion marker: {error:#}"
    );
    Ok(())
}

/// Run the named helper test and verify its completion marker.
fn run_drop_helper(test_name: &str) -> Result<()> {
    let root = TempDir::new()?;
    let deadline = Instant::now() + HELPER_STARTUP;
    let mut helper = Helper::spawn_for(test_name, root.path())?;
    let status = helper
        .wait_for_exit(deadline.saturating_duration_since(Instant::now()))
        .context("the drop-time lease helper did not exit in time")?;
    ensure!(
        status.success(),
        "the drop-time lease helper failed: {status}"
    );
    helper.finish().map_err(|failure| failure.error)?;
    verify_child_assertions(root.path())?;
    root.close()
        .context("remove the drop-time scratch directory")?;
    Ok(())
}

/// Require the child's completion marker and report a zero-test run.
///
/// A non-zero exit with the marker absent is a failed assertion. A zero exit
/// with the marker absent means the exact filter matched nothing, so the
/// parent refuses it rather than treating an empty run as a pass.
fn verify_child_assertions(scratch_path: &std::path::Path) -> Result<()> {
    let scratch = Dir::open_ambient_dir(scratch_path, ambient_authority())
        .context("open the drop-time scratch directory for verification")?;
    ensure!(
        scratch.exists(DROP_COMPLETION_MARKER),
        "the drop-time helper exited without completing its assertions; \
         the exact test name may match nothing"
    );
    Ok(())
}

/// Terminate only the root process, leaving its Job Object members alone.
///
/// The root's exit makes the supervisor's suspension step fail before it can
/// terminate the job, so the drop backstop sees an unconfirmed tree while the
/// child's transferred lease handle remains open only in this process.
#[cfg(windows)]
fn terminate_root_alone(process_id: u32) -> Result<()> {
    use crate::identifier_artefact_lease_support::TEARDOWN;
    use winsafe::{HPROCESS, co};

    let process = HPROCESS::OpenProcess(
        co::PROCESS::TERMINATE | co::PROCESS::SYNCHRONIZE,
        false,
        process_id,
    )
    .context("open the drop-time helper root for termination")?;
    process
        .TerminateProcess(1)
        .context("terminate the drop-time helper root")?;
    let limit = u32::try_from(TEARDOWN.as_millis()).unwrap_or(u32::MAX);
    let state = process
        .WaitForSingleObject(Some(limit))
        .context("wait for the terminated drop-time helper root")?;
    ensure!(
        state == co::WAIT::OBJECT_0,
        "the terminated drop-time helper root should signal, observed {state:?}"
    );
    Ok(())
}
