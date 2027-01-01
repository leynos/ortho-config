//! Property tests for the bounded depth of requirement-schema composition.
//!
//! The model tracks the active ancestor chain by probe index. Each generated
//! operation applies `RequiredSchemaStack::enter` or `enter_scoped` at a chain
//! length drawn across the whole allowed range, so the cases cover cycle
//! precedence at every depth, the exact ceiling and one beyond it, a refused
//! entry leaving the chain untouched, and the chain never exceeding
//! [`MAX_REQUIRED_SCHEMA_DEPTH`] through any sequence of enters and exits.

use proptest::prelude::*;

use super::schema::{MAX_REQUIRED_SCHEMA_DEPTH, RequiredSchemaError, RequiredSchemaStack};

/// Generate a probe type per index. Each `[u8; N]` has a distinct type name,
/// so the chain can be filled with genuinely distinct active ancestors.
macro_rules! declare_probes {
    ($($index:literal),* $(,)?) => {
        /// The type name a probe index selects.
        pub(super) fn probe_name(index: usize) -> &'static str {
            match index {
                $($index => std::any::type_name::<[u8; $index]>(),)*
                _ => panic!("probe index {index} is out of range"),
            }
        }

        /// Enter the probe type at `index` directly on `stack`.
        fn enter_at(
            stack: &mut RequiredSchemaStack,
            index: usize,
        ) -> Result<(), RequiredSchemaError> {
            match index {
                $($index => stack.enter::<[u8; $index]>(),)*
                _ => panic!("probe index {index} is out of range"),
            }
        }

        /// Enter the probe type at `index` through a scoped call whose closure
        /// records that it ran.
        pub(super) fn enter_scoped_at(
            stack: &mut RequiredSchemaStack,
            index: usize,
            invoked: &mut bool,
        ) -> Result<(), RequiredSchemaError> {
            match index {
                $($index => stack.enter_scoped::<[u8; $index], _>(|_| {
                    *invoked = true;
                    Ok(())
                }),)*
                _ => panic!("probe index {index} is out of range"),
            }
        }

        /// Leave the probe type at `index` if it is the innermost ancestor.
        fn leave_at(stack: &mut RequiredSchemaStack, index: usize) {
            match index {
                $($index => stack.leave::<[u8; $index]>(),)*
                _ => panic!("probe index {index} is out of range"),
            }
        }
    };
}

declare_probes!(
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49,
    50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64,
);

/// Model the outcome of admitting the probe at `candidate` behind `chain`.
fn expected_admission(chain: &[usize], candidate: usize) -> Result<(), RequiredSchemaError> {
    let name = probe_name(candidate);
    let mut names: Vec<&'static str> = chain.iter().map(|&i| probe_name(i)).collect();
    names.push(name);
    if chain.iter().any(|&i| probe_name(i) == name) {
        return Err(RequiredSchemaError::CyclicSchema { chain: names });
    }
    if chain.len() >= MAX_REQUIRED_SCHEMA_DEPTH {
        return Err(RequiredSchemaError::DepthExceeded {
            limit: MAX_REQUIRED_SCHEMA_DEPTH,
            chain: names,
        });
    }
    Ok(())
}

/// The active chain as names, for comparison with the stack.
fn chain_names(chain: &[usize]) -> Vec<&'static str> {
    chain.iter().map(|&i| probe_name(i)).collect()
}

/// One generated stack operation.
#[derive(Clone, Copy, Debug)]
enum Op {
    /// Enter the probe at the index directly.
    Enter(usize),
    /// Enter the probe at the index through a scoped call.
    Scoped(usize),
    /// Leave the innermost active ancestor.
    Exit,
}

/// Generate one stack operation with a candidate drawn across the range.
fn op_strategy() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0usize..=MAX_REQUIRED_SCHEMA_DEPTH).prop_map(Op::Enter),
        (0usize..=MAX_REQUIRED_SCHEMA_DEPTH).prop_map(Op::Scoped),
        Just(Op::Exit),
    ]
}

/// Apply a direct entry and update `model` when admission succeeds.
fn step_enter(
    stack: &mut RequiredSchemaStack,
    model: &mut Vec<usize>,
    candidate: usize,
) -> Result<(), TestCaseError> {
    let expected = expected_admission(model, candidate);
    let result = enter_at(stack, candidate);
    prop_assert_eq!(
        &result,
        &expected,
        "a direct entry must match the admission model"
    );
    if expected.is_ok() {
        model.push(candidate);
    }
    Ok(())
}

/// Apply a scoped entry and check restoration and callback gating.
fn step_scoped(
    stack: &mut RequiredSchemaStack,
    model: &[usize],
    candidate: usize,
) -> Result<(), TestCaseError> {
    let before = stack.chain().to_vec();
    let expected = expected_admission(model, candidate);
    let mut invoked = false;
    let result = enter_scoped_at(stack, candidate, &mut invoked);
    prop_assert_eq!(
        &result,
        &expected,
        "a scoped entry must match the admission model"
    );
    prop_assert_eq!(
        invoked,
        expected.is_ok(),
        "the closure must run only when admission succeeds"
    );
    prop_assert_eq!(
        stack.chain(),
        before.as_slice(),
        "a scoped call must restore the chain it entered with"
    );
    Ok(())
}

/// Apply one generated operation to the stack and its model.
fn apply_op(
    stack: &mut RequiredSchemaStack,
    model: &mut Vec<usize>,
    op: Op,
) -> Result<(), TestCaseError> {
    match op {
        Op::Enter(candidate) => step_enter(stack, model, candidate)?,
        Op::Scoped(candidate) => step_scoped(stack, model, candidate)?,
        Op::Exit => {
            if let Some(index) = model.pop() {
                leave_at(stack, index);
            }
        }
    }
    Ok(())
}

/// Build a stack holding the first `depth` probe types as active ancestors.
///
/// Every probe index within the ceiling names a distinct type, so each direct
/// entry is admitted until the stack is full.
pub(super) fn filled_stack(depth: usize) -> RequiredSchemaStack {
    let mut stack = RequiredSchemaStack::new();
    for index in 0..depth {
        enter_at(&mut stack, index).expect("a distinct probe enters below the ceiling");
    }
    stack
}

/// Build the active chain by repeated direct entries.
fn enter_prefix(chain: &[usize]) -> Result<RequiredSchemaStack, TestCaseError> {
    let mut stack = RequiredSchemaStack::new();
    for &index in chain {
        let outcome = enter_at(&mut stack, index);
        prop_assert!(
            outcome.is_ok(),
            "a distinct prefix entry must fit: {outcome:?}"
        );
    }
    Ok(stack)
}

proptest! {
    /// A starting chain of up to 64 distinct ancestors followed by one
    /// candidate: repeated completes a cycle, and a distinct candidate at 64
    /// is refused with the ordered chain.
    #[test]
    fn admission_refuses_repeats_and_over_depth_in_order(
        chain_len in 0usize..=MAX_REQUIRED_SCHEMA_DEPTH,
        candidate in 0usize..=MAX_REQUIRED_SCHEMA_DEPTH,
    ) {
        let chain: Vec<usize> = (0..chain_len).collect();
        let mut stack = enter_prefix(&chain)?;
        let before = stack.chain().to_vec();
        let expected = expected_admission(&chain, candidate);
        let mut invoked = false;
        let result = enter_scoped_at(&mut stack, candidate, &mut invoked);
        prop_assert_eq!(
            &result,
            &expected,
            "the outcome must match the depth and cycle model"
        );
        prop_assert_eq!(
            invoked,
            expected.is_ok(),
            "the closure must run only when admission succeeds"
        );
        prop_assert_eq!(
            stack.chain(),
            before.as_slice(),
            "a scoped call must restore the chain it entered with"
        );
    }

    /// Any sequence of direct and scoped entries and exits keeps the chain
    /// within the ceiling and consistent with the model. The sequence starts
    /// from a generated prefix of up to 64 distinct ancestors, so it also
    /// exercises operations at and beyond the ceiling.
    #[test]
    fn scoped_sequence_never_exceeds_the_ceiling(
        prefix_len in 0usize..=MAX_REQUIRED_SCHEMA_DEPTH,
        ops in prop::collection::vec(op_strategy(), 0..=32),
    ) {
        let mut model: Vec<usize> = (0..prefix_len).collect();
        let mut stack = enter_prefix(&model)?;
        for op in ops {
            apply_op(&mut stack, &mut model, op)?;
            let expected_chain = chain_names(&model);
            prop_assert_eq!(
                stack.chain(),
                expected_chain.as_slice(),
                "the stack must match the modelled active chain"
            );
            prop_assert!(
                stack.chain().len() <= MAX_REQUIRED_SCHEMA_DEPTH,
                "the chain must never exceed the ceiling"
            );
        }
    }
}
