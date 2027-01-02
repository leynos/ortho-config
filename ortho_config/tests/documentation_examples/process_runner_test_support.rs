//! Process-runner regressions owned by the infrastructure test target.

#[path = "process_runner.rs"]
mod implementation;

#[cfg(target_os = "linux")]
pub(super) use implementation::tree;
pub(super) use implementation::wait::{WaitProcess, wait_for_exit};
pub(super) use implementation::{Operation, Policy, Timing};
pub(super) use implementation::{
    RunHooks, capture, finish_wrapped_spawn, kill_child, no_before_spawn, poll_child,
    run_with_hooks, run_with_timing, spawn_guard, spawn_owned,
};
pub(crate) use implementation::{
    cleanup_incomplete, deadline_exceeded, run_with_observer, run_with_policy,
};

#[path = "process_runner_tests.rs"]
mod tests;
