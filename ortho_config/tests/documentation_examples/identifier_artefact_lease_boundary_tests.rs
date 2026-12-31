//! Query-path boundary regressions for the lease helper.
//!
//! The helper's waiting operations observe a live child while teardown is
//! untouched, while a failed drop-time backstop records a leak on the
//! fixture-owned record. These cases pin the exact side effects on both
//! paths so a query cannot silently signal, reap a live child, or start
//! teardown, and so a leak is observable without process-global state.

use super::Helper;
use crate::identifier_artefact_lease_support::{TeardownLeaks, is_wait_timeout};
use crate::process_liveness::process_is_active;
use anyhow::{Context, Result, ensure};
use serial_test::serial;
use std::time::Duration;
use tempfile::TempDir;

/// The qualified name of the passive helper this module drives.
const PASSIVE_HELPER: &str =
    "identifier_artefact_lease_teardown_tests::child_tests::passive_helper";

/// A query path observes a live child without signalling or reaping it.
#[test]
#[serial]
fn query_paths_observe_a_live_child_without_side_effects() -> Result<()> {
    let scratch = TempDir::new().context("create the query-boundary scratch directory")?;
    let mut helper = Helper::spawn_for(PASSIVE_HELPER, scratch.path())?;
    let root = helper.pid()?;
    let leaks = TeardownLeaks::new();
    helper.report_leaks_to(leaks.clone());

    ensure!(
        helper.reap_child_status()?.is_none(),
        "a live helper should report no exit status",
    );
    ensure!(
        helper.status.is_none(),
        "a live helper should not cache an exit status",
    );
    let error = helper
        .wait_for_exit(Duration::ZERO)
        .err()
        .context("a zero-limit wait should report a timeout")?;
    ensure!(
        is_wait_timeout(&error),
        "the expired wait should be reported as a wait timeout: {error:#}",
    );
    ensure!(
        helper.reap_child_status()?.is_none(),
        "the timed wait should leave the live child unreaped",
    );
    ensure!(
        process_is_active(root)?,
        "the timed wait must not signal the live child",
    );
    ensure!(
        !helper.is_confirmed() && !helper.teardown_failed(),
        "the query path must leave teardown untouched",
    );
    ensure!(
        leaks.count() == 0,
        "the query path must not record a leak: {}",
        leaks.count(),
    );

    // An unconfirmed drop still leaks through the explicit path, and the
    // fixture-owned record observes exactly that one leak (Unix); Windows
    // drains the job on kill alone and needs no leak.
    helper.kill_alone()?;
    ensure!(
        helper.reap_child_status()?.is_some(),
        "kill_alone should reap the root",
    );
    drop(helper);
    #[cfg(unix)]
    ensure!(
        leaks.count() == 1,
        "an unconfirmed drop should record one leaked handle: {}",
        leaks.count(),
    );
    #[cfg(windows)]
    ensure!(
        leaks.count() == 0,
        "a drained Windows job must not record a leaked handle: {}",
        leaks.count(),
    );
    Ok(())
}
