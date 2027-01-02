//! A per-contract allowance shared by every nested Cargo call in one test.
//!
//! nextest bounds each test as a whole, but a per-invocation deadline cannot
//! see that whole. A contract that makes several calls can therefore spend the
//! test's allowance on the earlier ones and be stopped by nextest before a
//! later call reports its own deadline; the failure then names nextest's
//! timeout rather than the invocation that hung. [`Budget`] closes that gap:
//! every call is bounded by the smaller of its own cap and what the contract
//! has left, and a call that starts with nothing left is reported as an
//! exhausted allowance naming itself.
//!
//! The budget is passed explicitly rather than kept in a thread-local. `cargo
//! test --test-threads=1` runs every test on one thread, so a thread-local
//! would silently accumulate the calls of unrelated contracts.

use anyhow::{Result, ensure};
use std::time::{Duration, Instant};

/// Longest the nested Cargo calls in one boundary contract may take together.
///
/// The boundary override grants 960 s per test. Sixty seconds stay outside the
/// budget for rendering fixture roots, reading manifests, and reporting, so the
/// calls between them may use 900 s. The budget is smaller than the allowance
/// for the same reason each per-call cap is: a bound that cannot be reached
/// before nextest stops the test reports nothing about the invocation that
/// hung.
pub(crate) const SCENARIO_ALLOWANCE: Duration = Duration::from_secs(900);

/// How long the preparation step may run before it is reported as hung.
///
/// Preparation (`make boundary-prepare`) runs outside every timed test: the
/// verified `cargo package` calls and the consumer dependency builds that the
/// timed contracts used to pay for inside their own allowance. It has no
/// nextest allowance to fit under, so its calls are not capped one by one. This
/// figure is a hang guard, not a budget: it is longer than any queue observed
/// on a shared host (33 minutes for the packaging pair on 2026-11-24) and
/// shorter than a CI job ceiling, so a wedged child is still reported, with its
/// output, rather than left for the job to cancel.
pub(crate) const PREPARATION_HANG_GUARD: Duration = Duration::from_secs(3 * 60 * 60);

/// A deadline shared by the nested Cargo calls in one contract.
///
/// Copy rather than borrowed, so a fixture can hold one without a lifetime
/// parameter on every type that reaches Cargo.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Budget {
    /// Instant at which the contract's shared allowance is spent.
    deadline: Instant,
    /// The whole allowance, for messages that say how much was granted.
    allowance: Duration,
    /// Whether this is the preparation step, whose calls have no per-call cap.
    preparation: bool,
}

impl Budget {
    /// Start a contract's shared allowance now.
    pub(crate) fn new() -> Self {
        Self::with_allowance(SCENARIO_ALLOWANCE, false)
    }

    /// Start the preparation step's allowance, and lift the per-call caps.
    ///
    /// The caps exist so a timed contract reports the invocation that hung
    /// before nextest stops the test. Preparation is not a nextest test body,
    /// so each call is bounded by the [`PREPARATION_HANG_GUARD`] alone.
    pub(crate) fn preparation() -> Self {
        Self::with_allowance(PREPARATION_HANG_GUARD, true)
    }

    /// Start an allowance of `allowance`, for regressions that cannot wait.
    #[cfg(test)]
    pub(crate) fn expiring_in(allowance: Duration) -> Self {
        Self::with_allowance(allowance, false)
    }

    /// Start an allowance of `allowance` now.
    fn with_allowance(allowance: Duration, preparation: bool) -> Self {
        Self {
            deadline: Instant::now() + allowance,
            allowance,
            preparation,
        }
    }

    /// What is left of the contract's shared allowance.
    ///
    /// [`super::process::run_with_deadline`] uses this to bound its wait for a
    /// sibling nested invocation. The wait must not outlive the allowance: a
    /// contract that queued behind a sibling for longer than it was granted
    /// has nothing left for its own child.
    pub(crate) fn remaining(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }

    /// The limit exhausted in diagnostics: a timed contract's allowance or the
    /// preparation step's hang guard, with the amount that was granted.
    fn exhausted_limit(&self) -> String {
        let seconds = self.allowance.as_secs();
        if self.preparation {
            format!("the preparation hang guard of {seconds} seconds")
        } else {
            format!("the boundary contract's {seconds} second allowance")
        }
    }

    /// Report an invocation whose wait for a sibling outlived the allowance.
    ///
    /// This is a distinct failure from a call that starts with nothing left:
    /// here the invocation did wait, and the diagnostic says so rather than
    /// suggesting it simply arrived too late.
    pub(crate) fn expired_while_waiting(&self, description: &str) -> anyhow::Error {
        anyhow::anyhow!(
            "{} was exhausted while {description} \
             waited for a sibling nested Cargo invocation to finish",
            self.exhausted_limit(),
        )
    }

    /// Bound one nested invocation by its own cap or the allowance, whichever is sooner.
    ///
    /// A call that starts after the allowance is spent is refused here rather
    /// than spawned with a zero deadline, so the error names the invocation
    /// that never ran and says why it could not.
    pub(crate) fn bound(&self, cap: Duration, description: &str) -> Result<Bound> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        ensure!(
            left > Duration::ZERO,
            "{} was exhausted before \
             {description} could start; an earlier nested Cargo invocation used it",
            self.exhausted_limit(),
        );
        // The preparation step is not a timed test body, so the call's own cap
        // (sized to fit nextest's per-test allowance) does not apply to it.
        let applicable_cap = if self.preparation { left } else { cap };
        let limited_by_allowance = left < applicable_cap;
        Ok(Bound {
            deadline: if limited_by_allowance {
                left
            } else {
                applicable_cap
            },
            limited_by_allowance,
        })
    }
}

/// The bound for one nested invocation, and which limit produced it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bound {
    /// How long the invocation may run.
    pub(crate) deadline: Duration,
    /// Whether the shared allowance, rather than the call's own cap, set it.
    pub(crate) limited_by_allowance: bool,
}

#[cfg(test)]
mod tests {
    //! Which limit sets a call's bound, and what an exhausted allowance says.

    use super::{Budget, PREPARATION_HANG_GUARD, SCENARIO_ALLOWANCE};
    use anyhow::{Result, ensure};
    use std::time::{Duration, Instant};

    /// A cap that fits inside the allowance is used unchanged.
    #[test]
    fn a_cap_shorter_than_the_allowance_is_used_as_is() -> Result<()> {
        let bound = Budget::new().bound(Duration::from_secs(5), "a probe")?;
        ensure!(
            bound.deadline == Duration::from_secs(5),
            "the call's own cap should be used unchanged, got {:?}",
            bound.deadline,
        );
        ensure!(
            !bound.limited_by_allowance,
            "a cap inside the allowance is not limited by it",
        );
        Ok(())
    }

    /// A cap longer than what is left is clamped, and says so.
    #[test]
    fn a_short_allowance_clamps_the_cap() -> Result<()> {
        let bound =
            Budget::expiring_in(SCENARIO_ALLOWANCE / 2).bound(SCENARIO_ALLOWANCE, "a probe")?;
        ensure!(
            bound.deadline <= SCENARIO_ALLOWANCE / 2,
            "the remaining allowance should clamp the cap, got {:?}",
            bound.deadline,
        );
        ensure!(
            bound.deadline > Duration::ZERO,
            "a clamped bound should still be usable, got {:?}",
            bound.deadline,
        );
        ensure!(
            bound.limited_by_allowance,
            "a clamped bound should report the allowance as its limit",
        );
        Ok(())
    }

    /// The preparation budget is not clamped by a timed contract's per-call cap.
    #[test]
    fn the_preparation_budget_lifts_the_per_call_cap() -> Result<()> {
        let bound = Budget::preparation().bound(Duration::from_secs(5), "a build")?;
        ensure!(
            !bound.limited_by_allowance,
            "preparation must not report a shortened per-call cap"
        );
        ensure!(
            bound.deadline > Duration::from_secs(60 * 60),
            "preparation should be bounded by the hang guard, not the call's cap, got {:?}",
            bound.deadline,
        );
        Ok(())
    }

    /// A spent allowance refuses the call and names the invocation.
    #[test]
    fn an_exhausted_allowance_names_the_invocation() {
        let error = Budget::expiring_in(Duration::ZERO)
            .bound(Duration::from_secs(5), "cargo metadata")
            .expect_err("a spent allowance cannot bound an invocation");
        let message = error.to_string();
        assert!(
            message.contains("cargo metadata")
                && message.contains("boundary contract's 0 second allowance")
                && message.contains("before cargo metadata could start"),
            "the error should name the timed allowance and invocation: {message}"
        );
    }

    /// A preparation budget whose hang guard has already expired.
    fn spent_preparation() -> Budget {
        let mut budget = Budget::preparation();
        budget.deadline = Instant::now();
        budget
    }

    /// Require `error` to name the preparation guard, its duration, the
    /// invocation, and the phase that exhausted the guard.
    fn assert_preparation_guard_names(error: &anyhow::Error, invocation: &str, phase: &str) {
        let message = error.to_string();
        let seconds = PREPARATION_HANG_GUARD.as_secs();
        assert!(
            message.contains("preparation hang guard")
                && message.contains(&format!("{seconds} seconds"))
                && message.contains(invocation)
                && message.contains(phase),
            "the error should name the preparation guard and {phase}: {message}"
        );
    }

    /// The preparation guard names itself when a call starts with none left.
    #[test]
    fn an_exhausted_preparation_guard_names_the_guard_and_invocation() {
        let error = spent_preparation()
            .bound(Duration::from_secs(5), "cargo package for ortho_l10n")
            .expect_err("a spent preparation guard cannot bound an invocation");
        assert_preparation_guard_names(
            &error,
            "cargo package for ortho_l10n",
            "before cargo package for ortho_l10n could start",
        );
    }

    /// Waiting past the preparation guard names it and the waiting invocation.
    #[test]
    fn an_exhausted_preparation_guard_names_a_sibling_wait() {
        let error = spent_preparation().expired_while_waiting("cargo package for ortho_l10n");
        assert_preparation_guard_names(
            &error,
            "cargo package for ortho_l10n",
            "waited for a sibling nested Cargo invocation",
        );
    }
}
