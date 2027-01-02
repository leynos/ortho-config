//! A fixed documentation-scenario envelope inside nextest's per-test ceiling.

use crate::process_runner::Policy;
use anyhow::{Result, ensure};
use std::time::{Duration, Instant};

// The workflow contract pins this to the actual nextest configuration. Reserve
// two cleanup allowances: child cleanup and time for the test to report it.
pub(super) const PER_TEST_SECONDS: u64 = 960;

/// Start one immutable wall-clock envelope; output never extends it.
pub(super) fn deadline() -> Instant {
    Instant::now()
        + Duration::from_secs(PER_TEST_SECONDS)
            .saturating_sub(Policy::build().cleanup_timeout().saturating_mul(2))
}

/// Report exhaustion before starting another operation in the same scenario.
///
/// A guarded operation still passes the absolute `deadline` to the runner,
/// which fits its own budget at its start and refuses a spawn past it.
pub(super) fn ensure_before(deadline: Instant) -> Result<()> {
    ensure!(
        Instant::now() < deadline,
        "documentation scenario exhausted its overall deadline"
    );
    Ok(())
}
