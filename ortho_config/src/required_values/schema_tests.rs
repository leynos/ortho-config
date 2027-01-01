//! Admission at the active schema boundary.
//!
//! This module is mounted from `required_values/mod.rs` as `schema_tests`
//! through `#[path = "schema_tests.rs"]`, so it can exercise the crate-private
//! stack state. It verifies admission of a new entry into
//! `RequiredSchemaStack` at the `MAX_REQUIRED_SCHEMA_DEPTH` limit: cycle
//! precedence (`CyclicSchema`) and the distinct-type refusal
//! (`DepthExceeded` with the ordered chain). Each case also asserts that the
//! composition callback is not invoked and that the stack is unchanged after a
//! refusal. The generated cases and the probe types live in the
//! `depth_prop_tests` module, mounted from `required_values/mod.rs`.

use super::depth_prop_tests::{enter_scoped_at, filled_stack, probe_name};
use super::schema::{MAX_REQUIRED_SCHEMA_DEPTH, RequiredSchemaError};
use anyhow::{Result, ensure};
use rstest::rstest;

#[rstest]
#[case::cycle(true)]
#[case::distinct(false)]
fn full_stack_refuses_entry_before_composition(#[case] cycle: bool) -> Result<()> {
    // Generated probes fill the stack with distinct ancestors, so the case
    // isolates admission from schema generation.
    let mut stack = filled_stack(MAX_REQUIRED_SCHEMA_DEPTH);
    ensure!(
        stack.chain().len() == MAX_REQUIRED_SCHEMA_DEPTH,
        "the prefix must occupy every slot"
    );
    let candidate = if cycle { 0 } else { MAX_REQUIRED_SCHEMA_DEPTH };
    let mut invoked = false;
    let before = stack.chain().to_vec();
    let result = enter_scoped_at(&mut stack, candidate, &mut invoked);
    ensure!(
        !invoked && stack.chain() == before,
        "rejected entry changed state"
    );
    let mut chain = before;
    chain.push(probe_name(candidate));
    let expected = if cycle {
        RequiredSchemaError::CyclicSchema { chain }
    } else {
        RequiredSchemaError::DepthExceeded {
            limit: MAX_REQUIRED_SCHEMA_DEPTH,
            chain,
        }
    };
    ensure!(
        result == Err(expected),
        "incorrect ordered error {result:?}"
    );
    Ok(())
}
