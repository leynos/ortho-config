//! Shared Windows process identifiers for tree ownership.
//!
//! Job Object queries and thread suspension live in separate modules; this
//! module holds the process identifier both of them use.

/// A Windows process identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ProcessId(u32);

impl ProcessId {
    /// Wrap a raw process identifier.
    pub(super) const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// The raw identifier the Windows API expects.
    pub(super) const fn raw(self) -> u32 {
        self.0
    }
}
