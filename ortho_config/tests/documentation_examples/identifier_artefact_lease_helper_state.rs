//! Teardown-state queries for the lease helper.
//!
//! These operations read the helper's private teardown state. They live in a
//! child module so the spawn harness stays within the module length cap.

use super::{Helper, TeardownState};

impl Helper {
    /// Whether supervisor-tree teardown confirmed the whole tree empty.
    pub(crate) fn is_confirmed(&self) -> bool {
        self.teardown == TeardownState::Confirmed
    }

    /// Whether the last teardown attempt could not confirm the tree.
    pub(crate) fn teardown_failed(&self) -> bool {
        self.teardown == TeardownState::Failed
    }

    /// Ensure teardown is attempted before a parent-held lease is released.
    ///
    /// A successful helper has finished its own work and needs no teardown.
    /// Any other state attempts the confirmed teardown once; its outcome
    /// remains visible through [`teardown_failed`](Self::teardown_failed).
    pub(crate) fn ensure_teardown(&mut self) {
        if self.is_confirmed() || self.status.is_some_and(|status| status.success()) {
            return;
        }
        let _ignored = self.terminate_tree();
    }
}
