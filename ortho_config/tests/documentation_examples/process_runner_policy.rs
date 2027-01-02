//! Operation-specific deadlines for documentation-test subprocesses.

use std::time::{Duration, Instant};

/// Bounds one documentation-test operation and its cleanup.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Policy {
    kind: &'static str,
    timeout: Duration,
    cleanup_timeout: Duration,
    output_limit: usize,
    /// An absolute enclosing deadline this operation must not outlive.
    ///
    /// Callers that share one scenario envelope pass it here so the runner
    /// computes the remaining budget from its own start rather than from a
    /// snapshot taken earlier; time spent between the snapshot and the spawn
    /// is charged to the operation instead of extending its budget.
    enclosing_deadline: Option<Instant>,
}

impl Policy {
    /// Fit inside the fixed scenario envelope after its cleanup reservations.
    pub(crate) const fn build() -> Self {
        Self::new(
            "build",
            Duration::from_secs(956),
            Duration::from_secs(2),
            1024 * 1024,
        )
    }

    /// Bound executable discovery independently from compilation and execution.
    pub(crate) const fn discovery() -> Self {
        Self::new(
            "discovery",
            Duration::from_secs(30),
            Duration::from_secs(2),
            1024 * 1024,
        )
    }

    /// Select an operation's hard deadline, cleanup allowance and capture bound.
    pub(crate) const fn new(
        kind: &'static str,
        timeout: Duration,
        cleanup_timeout: Duration,
        output_limit: usize,
    ) -> Self {
        Self {
            kind,
            timeout,
            cleanup_timeout,
            output_limit,
            enclosing_deadline: None,
        }
    }

    /// Bound the operation by an absolute enclosing deadline.
    ///
    /// The runner takes the earlier of this instant and its own operation
    /// budget, and refuses to spawn once the enclosing deadline has passed.
    pub(crate) fn bounded_until(self, deadline: Instant) -> Self {
        let enclosing_deadline = self
            .enclosing_deadline
            .map_or(deadline, |existing| existing.min(deadline));
        Self {
            enclosing_deadline: Some(enclosing_deadline),
            ..self
        }
    }

    pub(crate) const fn enclosing_deadline(self) -> Option<Instant> {
        self.enclosing_deadline
    }

    /// Fit the operation budget to its enclosing deadline at the runner's start.
    ///
    /// Returns `None` when the enclosing deadline is already in the past, so
    /// the runner refuses to start rather than spawning with no budget left;
    /// a deadline equal to `now` fits a zero budget, which the runner also
    /// refuses. With no enclosing deadline, the policy's own budget stands.
    pub(crate) fn fitted_to(self, now: Instant) -> Option<Self> {
        let timeout = match self.enclosing_deadline {
            Some(deadline) => self.timeout.min(deadline.checked_duration_since(now)?),
            None => self.timeout,
        };
        Some(Self { timeout, ..self })
    }

    /// Time held back from polling so cleanup can finish inside the budget.
    ///
    /// A short operation keeps at least half of its budget for the child to
    /// make progress.
    pub(crate) fn cleanup_reservation(self) -> Duration {
        self.cleanup_timeout.min(self.timeout / 2)
    }

    /// Leave at least half of a short operation for the child to make progress.
    /// For example, a 30-second discovery reserves two seconds for cleanup.
    pub(crate) fn work_timeout(self) -> Duration {
        self.timeout.saturating_sub(self.cleanup_reservation())
    }

    pub(crate) const fn timeout(self) -> Duration {
        self.timeout
    }

    pub(crate) const fn cleanup_timeout(self) -> Duration {
        self.cleanup_timeout
    }

    pub(crate) const fn output_limit(self) -> usize {
        self.output_limit
    }

    pub(crate) const fn kind_name(self) -> &'static str {
        self.kind
    }
}
