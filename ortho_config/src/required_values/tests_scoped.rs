//! Scoped schema traversal must preserve caller-owned ancestors.

use super::{RequiredSchemaError, RequiredSchemaStack};
use anyhow::{Result, ensure};
use rstest::rstest;
use std::any::type_name;

#[rstest]
fn a_failed_grandchild_does_not_corrupt_the_next_branch() -> Result<()> {
    let mut stack = RequiredSchemaStack::new();
    stack.enter::<u8>()?;
    let failure = stack.enter_scoped::<u16, _>(|parent| {
        parent.enter_scoped::<u32, _>(RequiredSchemaStack::enter::<u8>)
    });
    let expected = vec![
        type_name::<u8>(),
        type_name::<u16>(),
        type_name::<u32>(),
        type_name::<u8>(),
    ];
    ensure!(
        failure == Err(RequiredSchemaError::CyclicSchema { chain: expected }),
        "the cycle must include the rejected type in traversal order"
    );
    ensure!(
        stack.chain() == [type_name::<u8>()],
        "the caller must remain active"
    );
    stack.enter_scoped::<u16, _>(|parent| {
        *parent = RequiredSchemaStack::new();
        parent.enter::<u64>()
    })?;
    ensure!(
        stack.chain() == [type_name::<u8>()],
        "restore displaced ancestors"
    );
    Ok(())
}

#[rstest]
#[cfg_attr(ortho_config_dev_fast, ignore = "requires panic unwinding")]
fn unwind_restores_the_outer_chain() -> Result<()> {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let mut stack = RequiredSchemaStack::new();
    stack.enter::<u8>()?;
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        stack.enter_scoped::<u16, ()>(|_| std::panic::resume_unwind(Box::new("child")))
    }));
    ensure!(outcome.is_err(), "the child unwind must propagate");
    ensure!(
        stack.chain() == [type_name::<u8>()],
        "unwind must release only the child"
    );
    Ok(())
}

#[rstest]
fn diamond_allows_the_same_leaf_in_both_branches() -> Result<()> {
    let mut stack = RequiredSchemaStack::new();
    stack.enter_scoped::<u8, _>(|root| {
        root.enter_scoped::<u16, _>(|left| left.enter_scoped::<String, _>(|_| Ok(())))?;
        root.enter_scoped::<u32, _>(|right| right.enter_scoped::<String, _>(|_| Ok(())))
    })?;
    ensure!(
        stack.chain().is_empty(),
        "both branches must release the shared leaf"
    );
    Ok(())
}
