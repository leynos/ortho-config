//! Scoped schema traversal must preserve caller-owned ancestors.
//!
//! These tests exercise [`RequiredSchemaStack::enter_scoped`], defined in
//! `required_values/stack.rs`, as the runtime entry point for recursive schema
//! composition. They cover a failed nested collection and its ordered cycle
//! trace (`a_failed_grandchild_does_not_corrupt_the_next_branch`), restoration
//! of displaced ancestors, cleanup during panic unwinding
//! (`unwind_restores_the_outer_chain`) and shared leaves in a diamond
//! (`diamond_allows_the_same_leaf_in_both_branches`), plus the invariant that
//! an enclosing scope keeps its own ancestors while nested scopes succeed,
//! fail, unwind or are rejected.
//!
//! The module is mounted from `required_values/tests.rs` as the `scoped`
//! submodule through `#[path = "tests_scoped.rs"]` and uses
//! `super::{RequiredSchemaError, RequiredSchemaStack}`.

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

#[rstest]
fn a_nested_success_leaves_the_enclosing_ancestors_intact() -> Result<()> {
    let mut stack = RequiredSchemaStack::new();
    let (inner_chain, enclosing_chain) = stack.enter_scoped::<u8, _>(|root| {
        root.enter_scoped::<u16, _>(|enclosing| {
            let inner_chain =
                enclosing.enter_scoped::<u32, _>(|inner| Ok(inner.chain().to_vec()))?;
            Ok((inner_chain, enclosing.chain().to_vec()))
        })
    })?;
    ensure!(
        inner_chain == [type_name::<u8>(), type_name::<u16>(), type_name::<u32>()],
        "the inner scope must see its enclosing ancestors"
    );
    ensure!(
        enclosing_chain == [type_name::<u8>(), type_name::<u16>()],
        "the enclosing scope must keep its ancestors after a nested success"
    );
    ensure!(stack.chain().is_empty(), "every scope must release on exit");
    Ok(())
}

#[rstest]
fn a_caught_nested_failure_leaves_the_enclosing_ancestors_intact() -> Result<()> {
    let mut stack = RequiredSchemaStack::new();
    let (failure, enclosing_chain) = stack.enter_scoped::<u8, _>(|root| {
        root.enter_scoped::<u16, _>(|enclosing| {
            let failure = enclosing.enter_scoped::<u32, _>(|inner| {
                inner.enter::<u8>()?;
                Ok(())
            });
            Ok((failure, enclosing.chain().to_vec()))
        })
    })?;
    ensure!(
        matches!(failure, Err(RequiredSchemaError::CyclicSchema { .. })),
        "the nested entry must be rejected as a cycle"
    );
    ensure!(
        enclosing_chain == [type_name::<u8>(), type_name::<u16>()],
        "the enclosing scope must keep its ancestors after a nested failure"
    );
    Ok(())
}

#[rstest]
#[cfg_attr(ortho_config_dev_fast, ignore = "requires panic unwinding")]
fn a_caught_nested_unwind_leaves_the_enclosing_ancestors_intact() -> Result<()> {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let mut stack = RequiredSchemaStack::new();
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        stack.enter_scoped::<u8, _>(|root| {
            root.enter_scoped::<u16, _>(|enclosing| {
                let unwind = catch_unwind(AssertUnwindSafe(|| {
                    enclosing.enter_scoped::<u32, ()>(|_| {
                        std::panic::resume_unwind(Box::new("grandchild"));
                    })
                }));
                Ok((unwind.is_err(), enclosing.chain().to_vec()))
            })
        })
    }));
    let Ok(inner) = outcome else {
        anyhow::bail!("the outer scope must not unwind");
    };
    let (unwound, enclosing_chain) = inner?;
    ensure!(
        unwound,
        "the nested unwind must propagate to the enclosing scope"
    );
    ensure!(
        enclosing_chain == [type_name::<u8>(), type_name::<u16>()],
        "the enclosing scope must keep its ancestors after a nested unwind"
    );
    ensure!(stack.chain().is_empty(), "every scope must release on exit");
    Ok(())
}

#[rstest]
fn a_handwritten_leave_inside_a_scope_is_repaired_on_exit() -> Result<()> {
    let mut stack = RequiredSchemaStack::new();
    stack.enter::<u8>()?;
    stack.enter_scoped::<u16, _>(|child| {
        child.leave::<u16>();
        child.enter::<u32>()
    })?;
    ensure!(
        stack.chain() == [type_name::<u8>()],
        "restore must rebuild the view when a child popped the entered node"
    );
    stack.enter_scoped::<u16, _>(|child| {
        child.enter::<u32>()?;
        child.leave::<u32>();
        Ok(())
    })?;
    ensure!(
        stack.chain() == [type_name::<u8>()],
        "the enclosing chain must survive balanced handwritten entries"
    );
    Ok(())
}

#[rstest]
fn a_replaced_stack_is_repaired_on_exit() -> Result<()> {
    let mut stack = RequiredSchemaStack::new();
    stack.enter::<u8>()?;
    stack.enter_scoped::<u16, _>(|child| {
        *child = RequiredSchemaStack::new();
        child.enter::<u32>()?;
        child.enter::<u64>()
    })?;
    ensure!(
        stack.chain() == [type_name::<u8>()],
        "restore must rebuild the outer chain when a child replaced the stack"
    );
    stack.enter_scoped::<u16, _>(|child| {
        *child = RequiredSchemaStack::new();
        child.enter::<u32>()?;
        child.leave::<u32>();
        Ok(())
    })?;
    ensure!(
        stack.chain() == [type_name::<u8>()],
        "restore must rebuild the outer chain from an emptied replacement"
    );
    Ok(())
}

#[rstest]
fn rejected_entry_does_not_invoke_its_closure() -> Result<()> {
    let mut stack = RequiredSchemaStack::new();
    stack.enter::<u16>()?;
    let before = stack.chain().to_vec();
    let mut invoked = false;
    let rejected = stack.enter_scoped::<u16, _>(|_| {
        invoked = true;
        Ok(())
    });
    ensure!(
        matches!(rejected, Err(RequiredSchemaError::CyclicSchema { .. })),
        "an active ancestor must reject the scoped entry"
    );
    ensure!(
        !invoked,
        "the closure must not run when the entry is rejected"
    );
    ensure!(
        stack.chain() == before,
        "a rejected entry must leave the chain unchanged"
    );
    Ok(())
}
