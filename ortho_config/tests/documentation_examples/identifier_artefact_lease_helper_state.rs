//! Teardown-state queries and explicit finish for the lease helper.
//!
//! These operations read the helper's private teardown state and give a
//! caller the explicit fallible finish that [`Helper`]'s drop backstop cannot
//! provide. A failed finish returns the retained handles as a value, so the
//! caller decides how long the inherited lease stays held. A failed drop-time
//! teardown is reported on the helper's own leak record rather than through a
//! process-wide counter; the record exists only because its subscriber was
//! created before the drop.

use super::teardown::HelperHandles;
use super::{Helper, TeardownState};
use anyhow::Result;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A finish that could not confirm the tree.
///
/// The error is reported to the caller, and `retained` keeps the helper's
/// handles so the inherited lease stays held. Dropping `retained` closes those
/// handles and releases the lease, so a caller that still needs exclusion must
/// store or leak it.
pub(crate) struct FinishFailure {
    /// The teardown error that prevented confirmation.
    pub(crate) error: anyhow::Error,
    /// The handles kept alive to hold the inherited lease.
    pub(crate) retained: RetainedTree,
    /// How many teardown attempts had run when the failure was returned.
    pub(crate) attempts: usize,
}

/// The helper handles a failed finish retained.
pub(crate) struct RetainedTree(HelperHandles);

impl RetainedTree {
    /// Give the retained helper handles back to the caller.
    ///
    /// Dropping them closes the inherited lease, so the caller decides when
    /// that happens.
    pub(crate) fn into_inner(self) -> HelperHandles {
        self.0
    }
}

/// One test's record of the handles its failed drop-time teardowns leaked.
///
/// The record is an injected, fixture-owned value: a test subscribes its own
/// record to a helper before the drop, and only that helper writes to it.
/// Other helpers never touch it, so tests can count leaks without process-wide
/// shared state.
#[derive(Debug, Clone, Default)]
pub(crate) struct TeardownLeaks {
    /// The shared counter for this record's subscribers.
    count: Arc<AtomicUsize>,
}

impl TeardownLeaks {
    /// Create a record that no helper has reported to yet.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// The number of failed drop-time teardowns that reported to this record.
    pub(crate) fn count(&self) -> usize {
        self.count.load(Ordering::Relaxed)
    }

    /// Record one leaked handle on this record.
    fn record(&self) {
        self.count.fetch_add(1, Ordering::Relaxed);
    }
}

impl Helper {
    /// Whether supervisor-tree teardown confirmed the whole tree empty.
    pub(crate) fn is_confirmed(&self) -> bool {
        self.teardown == TeardownState::Confirmed
    }

    /// Whether the last teardown attempt could not confirm the tree.
    pub(crate) fn teardown_failed(&self) -> bool {
        self.teardown == TeardownState::Failed
    }

    /// How many teardown attempts have run.
    pub(crate) const fn teardown_attempts(&self) -> usize {
        self.teardown_attempts
    }

    /// Ensure teardown is attempted, returning an unconfirmed result.
    ///
    /// A successful helper has finished its own work and needs no teardown.
    /// Any other state attempts the confirmed teardown once; the error is
    /// returned rather than hidden, and the state remains visible through
    /// [`teardown_failed`](Self::teardown_failed).
    ///
    /// # Errors
    ///
    /// Returns the teardown error when the supervisor cannot confirm the tree.
    pub(crate) fn ensure_teardown(&mut self) -> Result<()> {
        if self.is_confirmed() || self.status.is_some_and(|status| status.success()) {
            return Ok(());
        }
        self.terminate_tree().map(|_report| ())
    }

    /// Finish the helper, returning a failure with its retained handles.
    ///
    /// A confirmed teardown, or a successfully finished helper, releases the
    /// handles normally. Any other failed teardown returns both the error and
    /// the handles as an explicit value; the caller owns that value and can
    /// keep the lease held for as long as it needs.
    ///
    /// # Errors
    ///
    /// Returns a [`FinishFailure`] carrying the teardown error and the retained
    /// handles when teardown could not confirm the tree.
    pub(crate) fn finish(mut self) -> std::result::Result<(), FinishFailure> {
        if self.handles.is_none() {
            return Ok(());
        }
        if self.is_confirmed() || self.status.is_some_and(|status| status.success()) {
            let _released = self.handles.take();
            return Ok(());
        }
        match self.terminate_tree() {
            Ok(_report) => {
                let _released = self.handles.take();
                Ok(())
            }
            Err(error) => {
                let Some(handles) = self.handles.take() else {
                    return Ok(());
                };
                Err(FinishFailure {
                    error,
                    retained: RetainedTree(handles),
                    attempts: self.teardown_attempts,
                })
            }
        }
    }

    /// Keep the handles alive after a drop-time failure.
    ///
    /// Drop cannot return a retained value, so this deliberately leaks the
    /// handles instead of closing the inherited lease. The explicit
    /// `Box::leak` records that the lifetime is the process, not the value.
    /// The leak is reported to this helper's own record, when one is
    /// subscribed, so a fixture can count it without shared global state.
    pub(super) fn leak_handles(&mut self) {
        if let Some(handles) = self.handles.take() {
            let _retained: &'static mut HelperHandles = Box::leak(Box::new(handles));
            if let Some(leaks) = self.leaks.as_ref() {
                leaks.record();
            }
        }
    }
}
