//! Property tests for recursive environment dictionary merging.
//!
//! The readable examples live in `merge.rs`. These properties cover the whole
//! generated input space: shared parents, prefix conflicts, and several
//! possible visitation orders.

use super::*;
use figment::util::nest;
use proptest::collection::vec;
use proptest::prelude::*;

/// A generated variable: a dotted key path and a leaf value.
#[derive(Debug, Clone)]
struct Variable {
    /// The dotted key path this variable nests under.
    path: String,
    /// The leaf value the variable assigns.
    value: Value,
}

impl Variable {
    /// Build the per-variable dictionary that `CsvEnv::collect_data` produces.
    fn entry(&self) -> Dict {
        nest(&self.path, self.value.clone())
            .into_dict()
            .expect("a dotted key always nests into a dictionary")
    }
}

/// Generate a dotted key path from a small alphabet so shared parents and
/// prefix conflicts are likely.
fn path_strategy() -> impl Strategy<Value = String> {
    vec(prop::sample::select(vec!["a", "b", "c"]), 1..4).prop_map(|segments| segments.join("."))
}

/// Generate a leaf value of any kind the environment provider can emit.
fn leaf_strategy() -> impl Strategy<Value = Value> {
    prop_oneof![
        any::<i32>().prop_map(Value::from),
        any::<bool>().prop_map(Value::from),
        "[a-z]{1,4}".prop_map(Value::from),
    ]
}

/// Generate one variable.
fn variable_strategy() -> impl Strategy<Value = Variable> {
    (path_strategy(), leaf_strategy()).prop_map(|(path, value)| Variable { path, value })
}

/// Generate variables whose paths are distinct, so no two entries write the
/// same leaf and the collision guarantee applies to the whole set.
fn distinct_variables_strategy() -> impl Strategy<Value = Vec<Variable>> {
    vec(variable_strategy(), 1..6).prop_filter("paths must be distinct", |variables| {
        let mut paths: Vec<&str> = variables
            .iter()
            .map(|variable| variable.path.as_str())
            .collect();
        paths.sort_unstable();
        paths.dedup();
        paths.len() == variables.len()
    })
}

/// Generate distinct variables together with one sort key per variable.
fn distinct_variables_with_order() -> impl Strategy<Value = (Vec<Variable>, Vec<u64>)> {
    distinct_variables_strategy().prop_flat_map(|variables| {
        let count = variables.len();
        (Just(variables), vec(any::<u64>(), count))
    })
}

/// Merge `entries` in the order given.
fn merge_entries(entries: &[Dict]) -> Result<Dict, Box<Error>> {
    entries.iter().cloned().try_fold(Dict::new(), merge_dicts)
}

/// Reorder `variables` by `keys`, keeping equal keys in generated order.
fn reordered(variables: &[Variable], keys: &[u64]) -> Vec<Variable> {
    let mut decorated: Vec<(u64, Variable)> = keys
        .iter()
        .copied()
        .zip(variables.iter().cloned())
        .collect();
    decorated.sort_by_key(|(key, _)| *key);
    decorated
        .into_iter()
        .map(|(_, variable)| variable)
        .collect()
}

/// The leaf paths that also have a descendant entry, in sorted order.
///
/// Each is an independent object/leaf conflict. More than one means the merge
/// reports whichever it meets first, which is not stable across orders.
fn conflicted_parents(variables: &[Variable]) -> Vec<String> {
    let mut parents: Vec<String> = variables
        .iter()
        .filter(|variable| {
            variables.iter().any(|other| {
                other
                    .path
                    .strip_prefix(&variable.path)
                    .is_some_and(|rest| rest.starts_with('.'))
            })
        })
        .map(|variable| variable.path.clone())
        .collect();
    parents.sort_unstable();
    parents.dedup();
    parents
}

/// Find the value at a dotted path in a merged dictionary.
fn value_at<'a>(dict: &'a Dict, path: &str) -> Option<&'a Value> {
    let mut segments = path.split('.');
    let first = segments.next()?;
    let mut value = dict.get(first)?;
    for segment in segments {
        let Value::Dict(_, child) = value else {
            return None;
        };
        value = child.get(segment)?;
    }
    Some(value)
}

proptest! {
    /// Distinct key paths succeed or fail identically whatever the visitation
    /// order. A single prefix conflict also reports the same path and message
    /// both ways; with several, the reported pair may differ, as documented.
    #[test]
    fn merged_results_are_order_independent(
        (variables, keys) in distinct_variables_with_order(),
    ) {
        let conflicts = conflicted_parents(&variables);
        let forward_entries: Vec<Dict> = variables.iter().map(Variable::entry).collect();
        let reordered_variables = reordered(&variables, &keys);
        let backward_entries: Vec<Dict> =
            reordered_variables.iter().map(Variable::entry).collect();

        let forward_result = merge_entries(&forward_entries);
        let backward_result = merge_entries(&backward_entries);

        match (forward_result, backward_result) {
            (Ok(forward_dict), Ok(backward_dict)) => {
                prop_assert!(
                    conflicts.is_empty(),
                    "a merge with conflicts {conflicts:?} succeeded",
                );
                prop_assert_eq!(
                    forward_dict,
                    backward_dict,
                    "a reordered merge changed the result",
                );
            }
            (Err(forward_error), Err(backward_error)) => {
                prop_assert!(
                    !conflicts.is_empty(),
                    "a merge without a conflict reported an error",
                );
                let forward_key = forward_error.path.join(".");
                let backward_key = backward_error.path.join(".");
                prop_assert!(
                    conflicts.contains(&forward_key),
                    "the collision `{forward_key}` is not one of {conflicts:?}",
                );
                prop_assert!(
                    conflicts.contains(&backward_key),
                    "the collision `{backward_key}` is not one of {conflicts:?}",
                );
                if conflicts.len() == 1 {
                    prop_assert_eq!(
                        forward_error.path.clone(),
                        backward_error.path.clone(),
                        "a reordered merge changed the only collision path",
                    );
                    prop_assert_eq!(
                        forward_error.to_string(),
                        backward_error.to_string(),
                        "a reordered merge changed the only collision message",
                    );
                }
            }
            (forward_outcome, backward_outcome) => prop_assert!(
                false,
                "a reordered merge changed the outcome: \
                 {forward_outcome:?} / {backward_outcome:?}",
            ),
        }
    }

    /// Two independent object/leaf conflicts both fail either way round, and
    /// each diagnostic names one of the two conflicting parents.
    #[test]
    fn independent_conflicts_fail_in_both_orders(
        first_parent in prop::sample::select(vec!["a", "b"]),
        second_parent in prop::sample::select(vec!["c", "d"]),
        first_value in leaf_strategy(),
        first_child_value in leaf_strategy(),
        second_value in leaf_strategy(),
        second_child_value in leaf_strategy(),
    ) {
        let entries = [
            Variable {
                path: first_parent.to_owned(),
                value: first_value,
            }
            .entry(),
            Variable {
                path: format!("{first_parent}.url"),
                value: first_child_value,
            }
            .entry(),
            Variable {
                path: second_parent.to_owned(),
                value: second_value,
            }
            .entry(),
            Variable {
                path: format!("{second_parent}.url"),
                value: second_child_value,
            }
            .entry(),
        ];
        let conflicting = [first_parent, second_parent];
        let mut reversed = entries.clone();
        reversed.reverse();

        for order in [entries.clone(), reversed] {
            match merge_entries(&order) {
                Ok(merged) => prop_assert!(
                    false,
                    "independent conflicts merged: {merged:?}",
                ),
                Err(error) => {
                    let key = error.path.join(".");
                    prop_assert!(
                        conflicting.contains(&key.as_str()),
                        "the collision `{key}` is not one of {conflicting:?}",
                    );
                }
            }
        }
    }

    /// Every generated leaf path survives a merge that reports no conflict.
    #[test]
    fn every_non_conflicting_leaf_path_survives(
        (variables, keys) in distinct_variables_with_order(),
    ) {
        let reordered_variables = reordered(&variables, &keys);
        let entries: Vec<Dict> = reordered_variables
            .iter()
            .map(Variable::entry)
            .collect();
        if let Ok(merged) = merge_entries(&entries) {
            for variable in &reordered_variables {
                prop_assert!(
                    value_at(&merged, &variable.path).is_some(),
                    "the leaf `{}` was lost",
                    variable.path,
                );
            }
        }
    }

    /// A scalar parent and an object child report the same collision in either
    /// visitation order.
    #[test]
    fn object_leaf_collisions_are_reported_in_both_orders(
        parent in prop::sample::select(vec!["a", "b", "c"]),
        child in "[a-z]{1,3}",
        parent_value in leaf_strategy(),
        child_value in leaf_strategy(),
    ) {
        let parent_entry = Variable {
            path: parent.to_owned(),
            value: parent_value,
        }
        .entry();
        let child_entry = Variable {
            path: format!("{parent}.{child}"),
            value: child_value,
        }
        .entry();

        let forward_result = merge_entries(&[parent_entry.clone(), child_entry.clone()]);
        let backward_result = merge_entries(&[child_entry, parent_entry]);

        match (forward_result, backward_result) {
            (Err(forward_error), Err(backward_error)) => {
                prop_assert_eq!(
                    forward_error.path.clone(),
                    backward_error.path.clone(),
                    "the collision path depended on the visitation order",
                );
                prop_assert_eq!(
                    forward_error.to_string(),
                    backward_error.to_string(),
                    "the collision message depended on the visitation order",
                );
            }
            (forward_outcome, backward_outcome) => prop_assert!(
                false,
                "a scalar parent and an object child did not both collide: \
                 {forward_outcome:?} / {backward_outcome:?}",
            ),
        }
    }

    /// Two leaves at one key keep the later value in whichever order they
    /// arrive.
    #[test]
    fn a_later_leaf_replaces_an_earlier_leaf(
        path in path_strategy(),
        first in leaf_strategy(),
        second in leaf_strategy(),
    ) {
        let first_entry = Variable {
            path: path.clone(),
            value: first.clone(),
        }
        .entry();
        let second_entry = Variable {
            path: path.clone(),
            value: second.clone(),
        }
        .entry();

        let forwards = merge_entries(&[first_entry.clone(), second_entry.clone()])
            .expect("two leaves at one key are a replacement");
        prop_assert_eq!(
            value_at(&forwards, &path),
            Some(&second),
            "the later leaf did not replace the earlier one",
        );

        let backwards = merge_entries(&[second_entry, first_entry])
            .expect("two leaves at one key are a replacement");
        prop_assert_eq!(
            value_at(&backwards, &path),
            Some(&first),
            "the later leaf did not replace the earlier one in the reverse order",
        );
    }
}
