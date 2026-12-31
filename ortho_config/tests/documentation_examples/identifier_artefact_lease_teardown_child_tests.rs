//! Child tests driven by the failed-teardown and drop regressions.
//!
//! Each test here is an ignored child process selected by exact qualified name.
//! They live apart from the parent-side helpers so the helper module keeps one
//! concern and stays within the length cap. The nested writer helper starts
//! the shared heartbeat writer with a null standard input so it never holds
//! the lease; the helper alone owns the inherited handle.

use crate::identifier_artefact_lease_support::{
    child_test_command, required_scratch, required_scratch_path,
};
use crate::process_runner;
use anyhow::{Context, Result};
use std::process::Stdio;
use std::time::Duration;

/// Wait to be killed so a fixture can force an unconfirmed teardown.
///
/// The helper must stay alive until the parent's supervisor-tree teardown
/// kills it: returning after a fixed sleep could let it exit before a parent
/// wait within its permitted window finishes, so the parent would tear down
/// an already-exited root instead of testing the live helper. The parent's
/// own bounds remain the test's deadline.
#[test]
#[ignore = "executed as a passive helper by the failed-teardown regression"]
pub(super) fn passive_helper() {
    wait_for_teardown();
}

/// Wait until the supervising process kills this helper.
///
/// A sleep loop has no natural expiry of its own; the helper exits only when
/// teardown signals it. The interval is well inside any parent bound.
fn wait_for_teardown() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

/// The qualified name of the heartbeat writer the drop helper starts.
const WRITER_PROBE: &str = "identifier_artefact_lease_inheritance_tests::nested_writer_probe";

/// Start a nested writer that does not hold the lease, then wait to be killed.
///
/// The parent passes this helper the private target's lease on standard input,
/// so the helper holds the lease. The nested writer is started with a null
/// standard input, matching a build script that never inherited the lease; it
/// appends to the heartbeat in the leased target until teardown kills it. The
/// writer's PID is announced in `writer_pid` so the contender can sample its
/// liveness at lease acquisition. The helper itself then waits for the
/// supervisor-tree teardown to kill it.
#[test]
#[ignore = "driven as a child process by the drop regression"]
fn nested_writer_helper() -> Result<()> {
    let scratch = required_scratch()?;
    let scratch_path = required_scratch_path()?;
    let mut command = child_test_command(WRITER_PROBE, &scratch_path)?;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let writer = process_runner::spawn_owned(command)
        .context("start the nested writer beneath the drop helper")?;
    scratch
        .write("writer_pid", writer.id().to_string())
        .context("announce the nested writer's PID")?;
    // Keep the writer wrapper alive with the helper, so the writer's
    // supervised tree stays owned until the parent's teardown reaches it.
    let _writer = writer;
    wait_for_teardown();
}
