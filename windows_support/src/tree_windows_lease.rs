//! Invocation-specific spawn lease shared by a supervisor and its command owner.
//!
//! A supervisor's job slot cannot prove that the command about to spawn
//! belongs to it: after one successful spawn, an unconfigured `CommandWrap`
//! has no owner hook to refuse it, and binding would overwrite the retained
//! root of the first tree. The spawner therefore opens a fresh invocation
//! lease before the `process-wrap` hook chain runs, binding it to the address
//! of the `CommandWrap` being spawned. Only an owner sharing this lease whose
//! `pre_spawn` runs inside that exact command's hook chain can acknowledge the
//! token, after it has created the job; a re-entrant spawn through another
//! command's owner is refused because its hook chain carries a different
//! `CommandWrap`. The spawner consumes the acknowledgement before starting a
//! process. A direct `CommandWrap::spawn` finds no open lease and is refused
//! before a job exists.

use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Source of distinct identifiers for spawn invocations.
static NEXT_INVOCATION: AtomicU64 = AtomicU64::new(1);

/// The state of one supervisor's spawn lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum LeaseState {
    /// No spawner invocation is open.
    #[default]
    Idle,
    /// The spawner opened the invocation identified by the token for one
    /// `CommandWrap` address.
    Armed {
        /// The invocation the spawner issued.
        token: u64,
        /// The address of the `CommandWrap` whose hook chain may acknowledge.
        command: usize,
    },
    /// The command's owner acknowledged the armed invocation in `pre_spawn`.
    Acknowledged(u64),
    /// The spawner consumed the acknowledgement before starting the process.
    Consumed(u64),
}

/// The shared lease that binds an acknowledgement to one spawn invocation.
#[derive(Debug, Default)]
pub(super) struct SpawnLease {
    /// The current lease state, guarded so transitions are atomic.
    state: Mutex<LeaseState>,
}

/// An open spawn invocation that returns the lease to idle when dropped.
#[derive(Debug)]
pub(super) struct SpawnInvocation<'lease> {
    /// The lease this guard opened.
    lease: &'lease SpawnLease,
    /// The unique token issued for this invocation.
    token: u64,
}

impl SpawnInvocation<'_> {
    /// Consume the acknowledgement of this invocation before a process starts.
    ///
    /// Returns `false` when no owner acknowledged this invocation, so the
    /// caller can refuse before starting a process.
    pub(super) fn consume_acknowledgement(&self) -> bool {
        self.lease.consume(self.token)
    }
}

impl Drop for SpawnInvocation<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.lease.state);
        let belongs_to_this_invocation = match *state {
            LeaseState::Armed { token, .. }
            | LeaseState::Acknowledged(token)
            | LeaseState::Consumed(token) => token == self.token,
            LeaseState::Idle => false,
        };
        if belongs_to_this_invocation {
            *state = LeaseState::Idle;
        }
    }
}

impl SpawnLease {
    /// Open a fresh invocation, refusing a supervisor that is already spawning.
    ///
    /// The returned guard keeps the lease out of [`LeaseState::Idle`] for the
    /// whole `spawn_with` call, even if a hook unwinds, so a concurrent spawn
    /// cannot share the acknowledgement.
    ///
    /// # Errors
    ///
    /// Returns an error when another spawn invocation still holds the lease.
    pub(super) fn open(&self, command: usize) -> io::Result<SpawnInvocation<'_>> {
        let mut state = lock(&self.state);
        if !matches!(*state, LeaseState::Idle) {
            return Err(io::Error::other(concat!(
                "this Supervisor already has a spawn in progress; ",
                "create a new CommandWrap and Supervisor for each spawn",
            )));
        }
        let token = NEXT_INVOCATION.fetch_add(1, Ordering::Relaxed);
        *state = LeaseState::Armed { token, command };
        Ok(SpawnInvocation { lease: self, token })
    }

    /// The token of the armed invocation for `command`, or `None` when none is
    /// open for that command.
    pub(super) fn armed_token(&self, command: usize) -> Option<u64> {
        if let LeaseState::Armed {
            token,
            command: armed,
        } = *lock(&self.state)
        {
            (armed == command).then_some(token)
        } else {
            None
        }
    }

    /// Acknowledge the armed invocation from the matching owner's `pre_spawn`.
    ///
    /// `command` is the address of the `CommandWrap` whose hook chain is
    /// running, so a re-entrant spawn through another command's owner cannot
    /// acknowledge this invocation.
    ///
    /// # Errors
    ///
    /// Returns an error when the invocation is no longer armed with `token`
    /// for `command`.
    pub(super) fn acknowledge(&self, token: u64, command: usize) -> io::Result<()> {
        let mut state = lock(&self.state);
        if *state != (LeaseState::Armed { token, command }) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                concat!(
                    "the spawn invocation is not armed; ",
                    "a configured command must be spawned through its Supervisor",
                ),
            ));
        }
        *state = LeaseState::Acknowledged(token);
        Ok(())
    }

    /// Consume the acknowledgement for `token` before a process starts.
    pub(super) fn consume(&self, token: u64) -> bool {
        let mut state = lock(&self.state);
        if *state == LeaseState::Acknowledged(token) {
            *state = LeaseState::Consumed(token);
            true
        } else {
            false
        }
    }
}

/// Lock the lease state, recovering from a poisoned mutex.
fn lock(state: &Mutex<LeaseState>) -> MutexGuard<'_, LeaseState> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}
