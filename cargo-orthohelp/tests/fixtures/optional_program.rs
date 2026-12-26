//! Run optional documentation tools under the shared process deadline.

use std::process::{Command, Output};
use std::time::Duration;
use test_helpers::process::run_with_deadline;

/// Runs `command`, returning `None` only when the program is not installed.
///
/// A missing processor gives this test nothing to drive, so it skips. Every
/// other failure -- a deadline, a cleanup failure, or a program that exists
/// but cannot be executed -- is returned and fails the test.
pub(crate) fn run_optional(
    command: Command,
    deadline: Duration,
    description: &str,
) -> anyhow::Result<Option<Output>> {
    match run_with_deadline(command, deadline, description) {
        Ok(output) => Ok(Some(output)),
        Err(error) if is_missing_program(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Returns whether the run failed because the program is not installed.
fn is_missing_program(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|io_error| io_error.kind() == std::io::ErrorKind::NotFound)
    })
}
