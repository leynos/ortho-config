//! Property tests for `RequiredSchemaStack::enter_scoped`.
//!
//! A generated tree of scopes drives a deterministic nested walk over the
//! stack. The reference model is the walker's own bookkeeping: a scope leaves
//! the chain it entered with, whether it succeeds, fails, unwinds or only
//! displaces ancestors. The stack is checked against that model after every
//! step, so incorrect cleanup at any depth or failure position fails the
//! property.
//!
//! The walker's deliberate unwind carries a private marker payload, so an
//! assertion failure inside a nested check escapes instead of being mistaken
//! for a generated unwind. Under `ortho_config_dev_fast` the Cranelift backend
//! does not run destructors during unwinding, so unwind cases are left out of
//! the generated strategy there.
//!
//! The module is mounted from `required_values/mod.rs` as
//! `tests_scoped_props` and uses the same `super::schema` types as the unit
//! tests.

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;

use super::schema::{RequiredSchemaError, RequiredSchemaStack};

/// How a generated scope leaves.
#[derive(Clone, Copy, Debug)]
enum End {
    /// Compose the children and return `Ok`.
    Ok,
    /// Compose the children, then re-enter this scope's own type.
    Fail,
    /// Compose the children, then unwind.
    Unwind,
    /// Replace the stack with an empty one before composing the children.
    Displace,
}

/// One node of a generated plan: how it ends and its child scopes.
#[derive(Clone, Debug)]
struct Node {
    /// Index into the probe types of the type this scope enters.
    probe: u8,
    /// How this scope leaves.
    end: End,
    /// Child scopes composed inside this one.
    children: Vec<Self>,
}

/// A generated plan: a forest of scopes composed one after another.
#[derive(Clone, Debug)]
struct Plan {
    /// Top-level scopes.
    roots: Vec<Node>,
}

/// What the reference model expects from walking a node.
#[derive(Clone, Debug, PartialEq)]
enum Expected {
    /// The scope returned `Ok`.
    Ok,
    /// The scope returned this ordered cycle chain.
    Cycle(Vec<&'static str>),
    /// The scope unwound.
    Unwind,
}

/// What an actual walk of a node produced.
#[derive(Debug)]
enum Walk {
    /// The scope returned `Ok`.
    Ok,
    /// The scope returned this ordered cycle chain.
    Cycle(Vec<&'static str>),
    /// The scope unwound and the unwind passed through this node.
    Unwind,
}

/// Marker payload for the deliberate unwind a generated scope raises.
///
/// `classify_caught` recognises only this type as an expected unwind, so any
/// other panic is re-raised rather than recorded as a `Walk::Unwind`.
struct GeneratedUnwind;

/// Unwind with the marker payload the walker classifies as `Walk::Unwind`.
fn generated_unwind() -> ! {
    std::panic::resume_unwind(Box::new(GeneratedUnwind))
}

/// Build a strategy for plans up to three levels deep.
fn plan_strategy() -> impl Strategy<Value = Plan> {
    prop::collection::vec(node_strategy(3), 0..=3).prop_map(|roots| Plan { roots })
}

/// Build a strategy for how a generated scope ends.
///
/// The Cranelift backend used under `ortho_config_dev_fast` does not run
/// destructors during unwinding, so the unwind end is generated only when that
/// cfg is absent.
fn end_strategy() -> BoxedStrategy<End> {
    if cfg!(ortho_config_dev_fast) {
        prop_oneof![Just(End::Ok), Just(End::Fail), Just(End::Displace)].boxed()
    } else {
        prop_oneof![
            Just(End::Ok),
            Just(End::Fail),
            Just(End::Unwind),
            Just(End::Displace),
        ]
        .boxed()
    }
}

/// Build a strategy for one node at `depth`.
fn node_strategy(depth: u32) -> impl Strategy<Value = Node> {
    let end = end_strategy();
    let children = if depth == 0 {
        Just(Vec::new()).boxed()
    } else {
        prop::collection::vec(node_strategy(depth - 1), 0..=3).boxed()
    };
    (0u8..4, end, children).prop_map(|(probe, chosen_end, child_nodes)| Node {
        probe,
        end: chosen_end,
        children: child_nodes,
    })
}

/// Return the type name a generated probe selects.
fn probe_name(probe: u8) -> &'static str {
    match probe {
        0 => std::any::type_name::<u8>(),
        1 => std::any::type_name::<u16>(),
        2 => std::any::type_name::<u32>(),
        _ => std::any::type_name::<u64>(),
    }
}

/// Run `compose` inside `stack`'s scope for the type named by `probe`.
fn enter_probe(
    stack: &mut RequiredSchemaStack,
    probe: u8,
    compose: impl FnOnce(&mut RequiredSchemaStack) -> Result<(), RequiredSchemaError>,
) -> Result<(), RequiredSchemaError> {
    match probe {
        0 => stack.enter_scoped::<u8, _>(compose),
        1 => stack.enter_scoped::<u16, _>(compose),
        2 => stack.enter_scoped::<u32, _>(compose),
        _ => stack.enter_scoped::<u64, _>(compose),
    }
}

/// Compute the model's outcome for `node` given the active `chain`.
fn expected(chain: &[&'static str], node: &Node) -> Expected {
    let name = probe_name(node.probe);
    if chain.contains(&name) {
        return Expected::Cycle(extended(chain, name));
    }
    let inner = entered_chain(chain, node);
    first_failing_child(&inner, node).unwrap_or_else(|| end_outcome(node.end, &inner, name))
}

/// Return `chain` with `name` pushed onto it.
fn extended(chain: &[&'static str], name: &'static str) -> Vec<&'static str> {
    let mut active = chain.to_vec();
    active.push(name);
    active
}

/// The chain the node's children run under.
fn entered_chain(chain: &[&'static str], node: &Node) -> Vec<&'static str> {
    if matches!(node.end, End::Displace) {
        Vec::new()
    } else {
        extended(chain, probe_name(node.probe))
    }
}

/// Return the first child outcome that is not `Ok`.
fn first_failing_child(inner: &[&'static str], node: &Node) -> Option<Expected> {
    node.children
        .iter()
        .map(|child| expected(inner, child))
        .find(|outcome| outcome != &Expected::Ok)
}

/// Map the node's own end onto the model's outcome.
fn end_outcome(end: End, inner: &[&'static str], name: &'static str) -> Expected {
    match end {
        End::Ok | End::Displace => Expected::Ok,
        End::Fail => Expected::Cycle(extended(inner, name)),
        End::Unwind => Expected::Unwind,
    }
}

/// Walk `node` inside `stack`, checking restoration after the scope exits.
fn walk(stack: &mut RequiredSchemaStack, node: &Node) -> Walk {
    let outer = stack.chain().to_vec();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        enter_probe(stack, node.probe, |active| compose(active, node))
    }));
    assert_eq!(
        stack.chain(),
        outer.as_slice(),
        "scope exit must restore the chain it entered with"
    );
    classify_caught(outcome)
}

/// Convert a caught scope exit into the walker's outcome.
///
/// Only `GeneratedUnwind` counts as an expected unwind; any other panic comes
/// from a failed assertion or a harness defect and is re-raised unchanged.
fn classify_caught(outcome: std::thread::Result<Result<(), RequiredSchemaError>>) -> Walk {
    match outcome {
        Ok(Ok(())) => Walk::Ok,
        Ok(Err(RequiredSchemaError::CyclicSchema { chain })) => Walk::Cycle(chain),
        Ok(Err(error @ RequiredSchemaError::DepthExceeded { .. })) => {
            // Generated plans are at most four scopes deep, so the depth
            // ceiling is unreachable here; a hit means the model is stale.
            panic!("a generated plan cannot exceed the depth limit: {error}")
        }
        Err(payload) if payload.is::<GeneratedUnwind>() => Walk::Unwind,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}

/// Compose `node`'s children and apply its own end inside its active scope.
fn compose(stack: &mut RequiredSchemaStack, node: &Node) -> Result<(), RequiredSchemaError> {
    if matches!(node.end, End::Displace) {
        *stack = RequiredSchemaStack::new();
    }
    for child in &node.children {
        match walk(stack, child) {
            Walk::Ok => {}
            Walk::Cycle(chain) => return Err(RequiredSchemaError::CyclicSchema { chain }),
            Walk::Unwind => generated_unwind(),
        }
    }
    match node.end {
        End::Fail => enter_probe(stack, node.probe, |_| Ok(())),
        End::Unwind => generated_unwind(),
        End::Ok | End::Displace => Ok(()),
    }
}

/// Convert an actual walk outcome into the model's vocabulary.
fn classify(outcome: Walk) -> Expected {
    match outcome {
        Walk::Ok => Expected::Ok,
        Walk::Cycle(chain) => Expected::Cycle(chain),
        Walk::Unwind => Expected::Unwind,
    }
}

/// Walk a top-level plan and compare every root with the reference model.
fn walk_plan(plan: &Plan) -> Result<(), TestCaseError> {
    let mut stack = RequiredSchemaStack::new();
    for root in &plan.roots {
        let actual = classify(walk(&mut stack, root));
        let model = expected(&[], root);
        prop_assert_eq!(
            &actual,
            &model,
            "the outcome must match the reference model"
        );
        prop_assert!(stack.chain().is_empty(), "the stack must end empty");
    }
    Ok(())
}

proptest! {
    /// Every generated tree restores the chain and reports the model's result.
    #[test]
    fn enter_scoped_restores_the_chain_after_every_scope(generated in plan_strategy()) {
        walk_plan(&generated)?;
    }
}

/// A foreign panic payload must propagate rather than being recorded as the
/// generated unwind.
#[test]
#[cfg_attr(ortho_config_dev_fast, ignore = "requires panic unwinding")]
fn a_foreign_panic_payload_propagates() {
    let outcome = std::panic::catch_unwind(|| -> Result<(), RequiredSchemaError> {
        std::panic::resume_unwind(Box::new("assertion failure"));
    });
    let escaped =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| classify_caught(outcome)));
    let Err(payload) = escaped else {
        panic!("a foreign panic must propagate instead of classifying as an unwind");
    };
    assert_eq!(
        payload.downcast_ref::<&str>().copied(),
        Some("assertion failure"),
        "the original panic payload must be preserved"
    );
}

/// The regression from #766: a pre-entered child must reject the generated
/// root, and that root must restore the pre-entered chain so a retry works.
#[test]
fn repeated_root_failure_restores_the_preexisting_child() {
    let mut stack = RequiredSchemaStack::new();
    if let Err(error) = stack.enter::<u8>() {
        panic!("the pre-entered child must start the chain: {error}");
    }
    let before = stack.chain().to_vec();
    let failure = walk_root(&mut stack);
    assert!(
        matches!(failure, Err(RequiredSchemaError::CyclicSchema { .. })),
        "the pre-entered child must reject the root"
    );
    assert_eq!(
        stack.chain(),
        before.as_slice(),
        "the failed root must leave only the caller's child"
    );
    stack.leave::<u8>();
    let retry = walk_root(&mut stack);
    assert!(retry.is_ok(), "a retry on the restored stack must succeed");
    assert!(
        stack.chain().is_empty(),
        "a successful root must release itself"
    );
}

/// Enter a root that composes a child already active on the stack.
fn walk_root(stack: &mut RequiredSchemaStack) -> Result<(), RequiredSchemaError> {
    stack.enter_scoped::<u16, _>(RequiredSchemaStack::enter::<u8>)
}
