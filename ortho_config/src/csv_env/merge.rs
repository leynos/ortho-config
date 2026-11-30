//! Recursive dictionary merging for independently nested environment entries.
//!
//! Figment's provider implementation uses an internal coalescing trait that
//! is not public. [`merge_dicts`] restores the behaviour the environment
//! provider needs, with one deliberate difference: a parent that is both a
//! scalar and an object is reported instead of being resolved by whichever
//! variable the platform enumerates last. `ScanEnvSource::scan` adapters such
//! as [`crate::MapEnv`] iterate a hash map, so silent replacement would make
//! the loaded configuration depend on an arbitrary iteration order.
//!
//! [`ScanEnvSource::scan`]: crate::ScanEnvSource::scan

use figment::{
    error::Error,
    value::{Dict, Value},
};

/// Merge an incoming nested entry into the dictionary collected so far.
///
/// The rules apply at every depth:
///
/// - two objects keep the union of their keys, merged recursively;
/// - a key present only in `incoming` is inserted;
/// - two leaves keep `incoming`, matching Figment's own `merge()` precedence;
/// - an object paired with a leaf is a collision, reported with the dotted
///   key path and both type names.
///
/// The collision check runs after both sides are known, so either visitation
/// order produces the same diagnostic.
pub(super) fn merge_dicts(existing: Dict, incoming: Dict) -> Result<Dict, Box<Error>> {
    merge_into(existing, incoming, &mut Vec::new())
}

/// Fold `incoming` into `existing`, recording the dotted key path as it walks.
///
/// `path` holds the keys above the current level; each iteration appends its
/// own key before descending so a collision reports the full path.
fn merge_into(
    mut existing: Dict,
    incoming: Dict,
    path: &mut Vec<String>,
) -> Result<Dict, Box<Error>> {
    for (key, incoming_value) in incoming {
        path.push(key.clone());
        let merged = match existing.remove(&key) {
            Some(existing_value) => merge_value(existing_value, incoming_value, path),
            None => Ok(incoming_value),
        };
        path.pop();
        existing.insert(key, merged?);
    }
    Ok(existing)
}

/// Decide the result of one key whose value appears on both sides.
///
/// The caller has already removed the existing value from its dictionary, so
/// a collision leaves the accumulator untouched apart from that removal; the
/// caller discards it and propagates the error.
fn merge_value(
    existing: Value,
    incoming: Value,
    path: &mut Vec<String>,
) -> Result<Value, Box<Error>> {
    match (existing, incoming) {
        (Value::Dict(_, existing_child), Value::Dict(tag, incoming_child)) => {
            merge_into(existing_child, incoming_child, path).map(|merged| Value::Dict(tag, merged))
        }
        (existing_value, incoming_value)
            if is_object(&existing_value) || is_object(&incoming_value) =>
        {
            Err(collision_error(path, &existing_value, &incoming_value))
        }
        (_, incoming_value) => Ok(incoming_value),
    }
}

/// Report whether `value` is a nested object rather than a leaf.
const fn is_object(value: &Value) -> bool {
    matches!(value, Value::Dict(..))
}

/// Build the diagnostic for an object/leaf collision at `path`.
///
/// The object is always named first, so both visitation orders yield the same
/// message. A diagnostic that reworded itself with iteration order would be
/// impossible to assert against.
fn collision_error(path: &[String], existing: &Value, incoming: &Value) -> Box<Error> {
    let (object_name, other_name) = if is_object(existing) {
        (value_type_name(existing), value_type_name(incoming))
    } else {
        (value_type_name(incoming), value_type_name(existing))
    };
    let mut error = Error::from(format!(
        "environment key `{}` conflicts: found {object_name} and {other_name}",
        path.join(".")
    ));
    // Structured consumers can inspect the path; `Display` prints the message,
    // which repeats it because this error carries no provider metadata.
    error.path = path.to_vec();
    Box::new(error)
}

/// Name a value's kind with the vocabulary of the file loader's diagnostics.
///
/// These are the same names `file::extends` reports for an invalid `extends`
/// value, so a user meets one set of type names across every provider.
const fn value_type_name(value: &Value) -> &'static str {
    match value {
        Value::String(..) => "string",
        Value::Char(..) => "char",
        Value::Bool(..) => "bool",
        Value::Num(..) => "number",
        Value::Empty(..) => "null",
        Value::Dict(..) => "object",
        Value::Array(..) => "array",
    }
}

#[cfg(test)]
#[path = "merge_proptests.rs"]
mod proptests;

#[cfg(test)]
mod tests {
    //! Unit tests for the recursive environment dictionary merge.

    use super::*;
    use figment::{util::nest, value::Empty};
    use rstest::rstest;

    /// Build the per-variable dictionary that `CsvEnv::collect_data` produces.
    fn entry(key: &str, value: impl Into<Value>) -> Dict {
        nest(key, value.into())
            .into_dict()
            .expect("a dotted key always nests into a dictionary")
    }

    /// Collect key/value pairs into a dictionary for an expected result.
    fn dict_of(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Dict {
        entries
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect()
    }

    /// Merge `entries` in the given order, starting from an empty dictionary.
    fn merge_in_order(entries: &[Dict]) -> Result<Dict, Box<Error>> {
        entries.iter().cloned().try_fold(Dict::new(), merge_dicts)
    }

    /// Generate every ordering of `items`.
    ///
    /// Two inputs yield two orders and three inputs yield six, which keeps
    /// the exhaustive enumeration cheap enough to run in a unit test.
    fn permutations<T: Clone>(items: &[T]) -> Vec<Vec<T>> {
        if items.len() <= 1 {
            return vec![items.to_vec()];
        }
        let mut orders = Vec::new();
        for index in 0..items.len() {
            let mut rest = items.to_vec();
            let head = rest.remove(index);
            for mut tail in permutations(&rest) {
                let mut order = vec![head.clone()];
                order.append(&mut tail);
                orders.push(order);
            }
        }
        orders
    }

    #[rstest]
    #[case(Value::from("text"), "string")]
    #[case(Value::from('c'), "char")]
    #[case(Value::from(true), "bool")]
    #[case(Value::from(1_i64), "number")]
    #[case(Value::from(Empty::Unit), "null")]
    #[case(Value::from(Dict::new()), "object")]
    #[case(Value::from(Vec::<Value>::new()), "array")]
    fn value_type_names_match_the_file_loader(#[case] value: Value, #[case] expected: &str) {
        assert_eq!(
            value_type_name(&value),
            expected,
            "unexpected type name for {value:?}"
        );
    }

    #[test]
    fn sibling_nested_keys_coexist_in_every_order() {
        let url = "postgres://localhost/app";
        let entries = [
            entry("database.url", url),
            entry("database.pool_size", 8_i64),
        ];
        let expected = dict_of([(
            "database",
            Value::from(dict_of([
                ("pool_size", Value::from(8_i64)),
                ("url", Value::from(url)),
            ])),
        )]);

        for order in permutations(&entries) {
            let merged = merge_in_order(&order).expect("sibling keys do not conflict");
            assert_eq!(
                merged, expected,
                "merge order {order:?} changed the sibling result"
            );
        }
    }

    #[test]
    fn three_level_siblings_survive_in_every_order() {
        let entries = [
            entry("a.b.c", 1_i64),
            entry("a.b.d", 2_i64),
            entry("a.e", 3_i64),
        ];
        let expected = dict_of([(
            "a",
            Value::from(dict_of([
                (
                    "b",
                    Value::from(dict_of([
                        ("c", Value::from(1_i64)),
                        ("d", Value::from(2_i64)),
                    ])),
                ),
                ("e", Value::from(3_i64)),
            ])),
        )]);

        for order in permutations(&entries) {
            let merged = merge_in_order(&order).expect("three-level siblings do not conflict");
            assert_eq!(
                merged, expected,
                "merge order {order:?} changed the three-level result"
            );
        }
    }

    #[test]
    fn parent_scalar_and_child_object_conflict_in_every_order() {
        let entries = [
            entry("database", "postgres://localhost/app"),
            entry("database.url", "postgres://localhost/app"),
        ];
        let mut messages = Vec::new();

        for order in permutations(&entries) {
            let error = merge_in_order(&order)
                .expect_err("a parent scalar and a child object must not coexist");
            let message = error.to_string();
            assert!(
                message.contains("`database`"),
                "diagnostic must name the conflicting key: {message}"
            );
            assert!(
                message.contains("object") && message.contains("string"),
                "diagnostic must name both types: {message}"
            );
            messages.push(message);
        }

        let first = messages
            .first()
            .expect("two permutations produce two diagnostics");
        assert!(
            messages.iter().all(|message| message == first),
            "visitation order changed the diagnostic: {messages:?}"
        );
    }

    #[test]
    fn collision_names_the_dotted_path_for_deep_keys() {
        let error = merge_in_order(&[entry("a.b", "leaf"), entry("a.b.c", 1_i64)])
            .expect_err("a scalar and an object must not share `a.b`");
        let message = error.to_string();

        assert!(
            message.contains("`a.b`"),
            "diagnostic must name the full dotted path: {message}"
        );
        assert_eq!(
            error.path,
            vec!["a".to_owned(), "b".to_owned()],
            "the structured path must match the message"
        );
    }

    #[test]
    fn later_leaf_replaces_an_earlier_leaf() {
        let merged = merge_in_order(&[entry("port", 1_i64), entry("port", 2_i64)])
            .expect("two leaves at one key are a replacement, not a collision");

        assert_eq!(
            merged,
            dict_of([("port", Value::from(2_i64))]),
            "the later leaf must win, matching Figment's merge precedence"
        );
    }
}
