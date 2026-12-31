//! Acknowledgement-ordering regression for the lease transfer.
//!
//! The parent acknowledges the transfer only after it owns a duplicate. These
//! tests delay that acknowledgement and prove the helper does not continue
//! until it arrives, so a helper that skipped the wait fails rather than
//! relying on a race.

use super::super::spawn;
use crate::identifier_artefact_lease_support::{HELPER_STARTUP, wait_for_marker};
use anyhow::{Context, Result, ensure};
use cap_std::{ambient_authority, fs::Dir};
use std::time::{Duration, Instant};
use tempfile::TempDir;

/// How long the helper is held without an acknowledgement before the test
/// checks that it has not continued.
const ACKNOWLEDGEMENT_HOLD: Duration = Duration::from_millis(500);

/// The contention helper waits for the parent acknowledgement before continuing.
///
/// The parent waits for `lease-sent`, deliberately defers `retain`, and checks
/// that the helper has not written `source-closed` (its post-acknowledgement
/// step) while the acknowledgement is withheld. Removing the acknowledgement
/// wait in `offer` makes the helper write it immediately and fails this test.
#[test]
fn the_helper_waits_for_the_acknowledgement_before_continuing() -> Result<()> {
    let root = TempDir::new()?;
    let scratch = Dir::open_ambient_dir(root.path(), ambient_authority())?;
    let deadline = Instant::now() + HELPER_STARTUP;
    let (mut helper, receiver) = spawn(
        "identifier_artefact_e2e_support::lease::transfer::tests::transfer_helper",
        root.path(),
    )?;
    wait_for_marker(
        &mut helper,
        &scratch,
        "lease-sent",
        deadline.saturating_duration_since(Instant::now()),
    )?;
    std::thread::sleep(ACKNOWLEDGEMENT_HOLD);
    ensure!(
        !scratch.exists("source-closed"),
        "the helper continued past the transfer before the parent acknowledged it"
    );
    ensure!(
        helper.reap_child_status()?.is_none(),
        "the helper exited before the parent acknowledged the transfer"
    );
    receiver.retain(&mut helper, &scratch, deadline)?;
    let status = helper
        .wait_for_exit(deadline.saturating_duration_since(Instant::now()))
        .context("the transfer helper did not exit after acknowledgement")?;
    ensure!(status.success(), "the transfer helper failed: {status}");
    ensure!(
        scratch.exists("source-closed"),
        "the helper did not continue after the acknowledgement"
    );
    helper.finish().map_err(|failure| failure.error)?;
    Ok(())
}
