//! Bounded waits and report reads for the identifier-artefact lease tests.
//!
//! Every wait names its own observed condition and fails as soon as the second
//! process exits, so a failure says which wait it was in rather than only that
//! one timed out. The heartbeat helpers read a length that only grows while a
//! writer lives; the report reader extracts one `name=value` line.

use super::{HEARTBEAT_FILE, Helper, POLL_INTERVAL};
use anyhow::{Context, Result, ensure};
use cap_std::fs::Dir;
use std::time::{Duration, Instant};

/// The two diagnostics a bounded wait can produce.
#[derive(Clone, Copy)]
struct WaitDiagnostics<'a> {
    /// Reported when the helper exits before the condition holds.
    exited: &'a str,
    /// Reported when the condition is still false at the limit.
    timed_out: &'a str,
}

/// Poll `is_ready` while the helper is alive, giving up at `limit`.
///
/// Each caller names its own observed condition in `diagnostics`, so a
/// failure still says which wait it was in rather than only that one timed
/// out.
fn wait_until<Ready>(
    helper: &mut Helper,
    limit: Duration,
    diagnostics: WaitDiagnostics<'_>,
    is_ready: Ready,
) -> Result<()>
where
    Ready: Fn() -> bool,
{
    let deadline = Instant::now() + limit;
    loop {
        ensure!(helper.try_status()?.is_none(), "{}", diagnostics.exited);
        if is_ready() {
            return Ok(());
        }
        ensure!(Instant::now() < deadline, "{}", diagnostics.timed_out);
        std::thread::sleep(POLL_INTERVAL);
    }
}

/// Wait for the second process to write `marker`, failing if it exits first.
pub(crate) fn wait_for_marker(
    helper: &mut Helper,
    scratch: &Dir,
    marker: &str,
    limit: Duration,
) -> Result<()> {
    wait_until(
        helper,
        limit,
        WaitDiagnostics {
            exited: &format!("the second test process exited before writing the `{marker}` marker"),
            timed_out: &format!(
                "timed out waiting for the second test process to write `{marker}`"
            ),
        },
        || scratch.exists(marker),
    )
}

/// The heartbeat's current length in the leased target, or zero when absent.
pub(crate) fn heartbeat_length(target: &Dir) -> u64 {
    target
        .metadata(HEARTBEAT_FILE)
        .map_or(0, |metadata| metadata.len())
}

/// Wait until the nested writer's heartbeat has reached `minimum` bytes.
///
/// The wait fails as soon as the helper exits, so a helper that died before
/// starting its writer is reported as that, rather than as a timeout.
pub(crate) fn wait_for_heartbeat(
    helper: &mut Helper,
    target: &Dir,
    minimum: u64,
    limit: Duration,
) -> Result<()> {
    wait_until(
        helper,
        limit,
        WaitDiagnostics {
            exited: &format!(
                concat!(
                    "the second test process exited before its nested writer reached ",
                    "{minimum} heartbeat bytes in the leased target",
                ),
                minimum = minimum,
            ),
            timed_out: "timed out waiting for the nested writer's heartbeat in the leased target",
        },
        || heartbeat_length(target) >= minimum,
    )
}

/// The heartbeat length after `span`, so a caller can compare the two samples.
pub(crate) fn heartbeat_after(target: &Dir, span: Duration) -> u64 {
    std::thread::sleep(span);
    heartbeat_length(target)
}

/// Read one `name=value` line from the second process's report.
pub(crate) fn report_field<'a>(report: &'a str, name: &str) -> Result<&'a str> {
    report
        .lines()
        .find_map(|line| {
            line.strip_prefix(name)
                .and_then(|rest| rest.strip_prefix('='))
        })
        .with_context(|| format!("the second test process's report omitted `{name}`"))
}
