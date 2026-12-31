//! Report publishing and acknowledgement waits for the lease-teardown helpers.
//!
//! Each ignored child helper publishes a report under a final name and holds
//! its lease until the parent acknowledges it. These functions live beside the
//! child tests that call them so the helpers module stays within its length
//! cap.

use super::super::{REPORT_FILE, REPORT_PARTIAL};
use crate::identifier_artefact_lease_support::POLL_INTERVAL;
use anyhow::{Context, Result, ensure};
use cap_std::fs::Dir;
use std::time::{Duration, Instant};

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
