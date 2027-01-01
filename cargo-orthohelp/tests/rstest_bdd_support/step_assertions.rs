//! Shared failure reporting for behavioural step definitions.
//!
//! Steps return [`StepResult`] so a failed expectation reports the scenario
//! failure with its diagnostic instead of aborting the harness. Clippy's
//! `panic_in_result_fn` rule forbids assertion macros in such functions, so
//! these helpers return the message as an error.

use crate::rstest_bdd_support::behaviour::steps::StepResult;

/// Fails the scenario with `message` unless `condition` holds.
pub(crate) fn require(condition: bool, message: impl Into<String>) -> StepResult<()> {
    if condition {
        Ok(())
    } else {
        Err(message.into().into())
    }
}
