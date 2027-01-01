//! Admission at the active schema boundary.
//!
//! This module is mounted from `schema.rs` as `tests` through
//! `#[path = "schema_tests.rs"]`, so it can reach the crate-private schema
//! types. It verifies admission of a new entry into `RequiredSchemaStack` at the
//! `MAX_REQUIRED_SCHEMA_DEPTH` limit: cycle precedence (`CyclicSchema`) and
//! the distinct-type refusal (`DepthExceeded` with the ordered chain). Each
//! case also asserts that the composition callback is not invoked and that
//! the stack is unchanged after a refusal. The generated cases live in the
//! `depth_prop_tests` module, mounted from `required_values/mod.rs`.

use super::{MAX_REQUIRED_SCHEMA_DEPTH, RequiredSchemaError, RequiredSchemaStack};
use anyhow::{Result, ensure};
use rstest::rstest;
use std::any::type_name;

#[rstest]
#[case::cycle(true)]
#[case::distinct(false)]
fn full_stack_refuses_entry_before_composition(#[case] cycle: bool) -> Result<()> {
    // Distinct synthetic ancestors isolate admission from schema generation.
    const NAMES: &str = concat!(
        "01 02 03 04 05 06 07 08 09 10 11 12 13 14 15 16 ",
        "17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32 ",
        "33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 ",
        "49 50 51 52 53 54 55 56 57 58 59 60 61 62 63",
    );
    let mut stack = RequiredSchemaStack::new();
    ensure!(stack.chain().is_empty(), "a new traversal starts at zero");
    stack.enter::<u8>()?;
    stack.chain.extend(NAMES.split_whitespace());
    let mut invoked = false;
    let before = stack.chain().to_vec();
    let mut compose = |_: &mut RequiredSchemaStack| {
        invoked = true;
        Ok(())
    };
    let result = if cycle {
        stack.enter_scoped::<u8, _>(&mut compose)
    } else {
        stack.enter_scoped::<u16, _>(&mut compose)
    };
    ensure!(
        !invoked && stack.chain() == before,
        "rejected entry changed state"
    );
    let mut chain = before;
    let expected = if cycle {
        chain.push(type_name::<u8>());
        RequiredSchemaError::CyclicSchema { chain }
    } else {
        chain.push(type_name::<u16>());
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
