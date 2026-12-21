//! Safe Windows operations for `OrthoConfig` test supervision.
//!
//! Native handles stay inside the adapter. The portable report can be
//! inspected on any host, but only the supervisor can issue one.
use std::fmt;

#[cfg(windows)]
mod native;
#[cfg(windows)]
pub use native::{available, receive_lease};
#[cfg(windows)]
#[path = "tree_windows.rs"]
pub mod tree;

#[cfg(any(windows, test, kani))]
mod boundary;

/// The state confirmed by one supervisor-tree teardown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeTermination {
    /// The outer job's aggregated active-process count when confirmation ran.
    active_processes: u32,
}

impl TreeTermination {
    /// Accounting can reach zero before the root handle signals. The lease
    /// stays held until both observations agree that teardown has finished.
    #[cfg(any(windows, test, kani))]
    pub(crate) fn confirmed(root_exited: bool, active_processes: u32) -> Option<Self> {
        (root_exited && active_processes == 0).then_some(Self { active_processes })
    }

    /// The outer job's aggregated active-process count at confirmation.
    ///
    /// Confirmed teardown always reports zero; the accessor exists so a
    /// regression can assert the count it actually observed.
    #[must_use]
    pub const fn active_processes(self) -> u32 {
        self.active_processes
    }
}

impl fmt::Display for TreeTermination {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "terminated the owned Job Object; {} active processes remained",
            self.active_processes,
        )
    }
}

/// Cover both root states and the full native accounting range.
#[cfg(kani)]
#[kani::proof]
fn confirmation_requires_two_observations() {
    let exited: bool = kani::any();
    let count: u32 = kani::any();
    match TreeTermination::confirmed(exited, count) {
        Some(report) => {
            assert!(exited, "the root must have signalled");
            assert_eq!(count, 0, "the job must be empty");
            assert_eq!(report.active_processes(), count, "retain observed count");
        }
        None => assert!(
            !exited || count > 0,
            "all completed trees must be confirmed"
        ),
    }
}
