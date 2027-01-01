//! Process-tree ownership on platforms without a supported tree wrapper.
//!
//! The workspace supervises test subprocesses on Unix and Windows only. Other
//! targets can compile the shared API, but teardown reports `Unsupported`
//! rather than pretending that a tree was owned or terminated.

use process_wrap::std::{ChildWrapper, CommandWrap};
use std::fmt;
use std::io;
use std::time::Duration;

/// The state a teardown could confirm on this platform.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TreeTermination;

impl fmt::Display for TreeTermination {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("no process-tree teardown is supported on this platform")
    }
}

/// A handle that would terminate the whole tree of one spawned command.
#[derive(Debug, Clone, Copy, Default)]
pub struct Supervisor;

impl Supervisor {
    /// Create a supervisor for a platform without a tree owner.
    pub(super) const fn new() -> Self {
        Self
    }

    /// Report that supervisor-tree teardown is unavailable here.
    ///
    /// # Errors
    ///
    /// Always returns `Unsupported`.
    pub fn terminate(
        &self,
        _child: &mut dyn ChildWrapper,
        _budget: Duration,
    ) -> io::Result<TreeTermination> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "process-tree supervision is unsupported on this platform",
        ))
    }
}

/// Configure a wrapped command, which this platform cannot own.
pub fn configure(_command: &mut CommandWrap) -> Supervisor {
    Supervisor
}

/// Configure a wrapped command for session isolation, which this platform
/// cannot own.
pub fn configure_session(_command: &mut CommandWrap) -> Supervisor {
    Supervisor
}

/// Spawn a command without a tree owner.
///
/// Platform support for process-tree ownership is unavailable here, so this
/// is the ordinary wrapped spawn. Teardown still reports `Unsupported`.
///
/// # Errors
///
/// Returns the spawn or wrapper error.
pub fn spawn(
    command: &mut CommandWrap,
    _supervisor: &Supervisor,
) -> io::Result<Box<dyn ChildWrapper>> {
    command.spawn()
}
