//! Declarative merge trait and JSON merge mechanics.

use serde_json::{Map, Value};

use crate::OrthoResult;

use super::MergeLayer;

/// Trait implemented by derive-generated merge state machines.
///
/// # Feature Requirements
///
/// Declarative merging requires the `serde_json` feature (enabled by default).
/// The derive-generated implementations use [`serde_json::Value`] for layer
/// composition and will not compile without this feature.
///
/// # Example
///
/// ```rust
/// use ortho_config::declarative::{from_value, merge_value, MergeComposer, MergeLayer};
/// use ortho_config::DeclarativeMerge;
/// use serde::Deserialize;
/// use serde_json::json;
///
/// #[derive(Debug, Deserialize, PartialEq)]
/// struct AppSettings {
///     port: u16,
/// }
///
/// #[derive(Default)]
/// struct AppSettingsMerge {
///     buffer: serde_json::Value,
/// }
///
/// impl DeclarativeMerge for AppSettingsMerge {
///     type Output = AppSettings;
///
///     fn merge_layer(&mut self, layer: MergeLayer<'_>) -> ortho_config::OrthoResult<()> {
///         merge_value(&mut self.buffer, layer.into_value());
///         Ok(())
///     }
///
///     fn finish(self) -> ortho_config::OrthoResult<Self::Output> {
///         from_value(self.buffer)
///     }
/// }
///
/// let mut composer = MergeComposer::new();
/// composer.push_defaults(json!({"port": 3000}));
/// composer.push_cli(json!({"port": 4000}));
///
/// let mut merge = AppSettingsMerge::default();
/// for layer in composer.layers() {
///     merge.merge_layer(layer)?;
/// }
/// let settings = merge.finish()?;
/// assert_eq!(settings.port, 4000);
/// # Ok::<(), std::sync::Arc<ortho_config::OrthoError>>(())
/// ```
pub trait DeclarativeMerge: Sized {
    /// Output type returned after applying all layers.
    type Output;

    /// Merge an additional layer into the accumulated state.
    ///
    /// # Errors
    ///
    /// Implementations may return an [`crate::OrthoError`] when a layer cannot be
    /// deserialized or validated.
    fn merge_layer(&mut self, layer: MergeLayer<'_>) -> OrthoResult<()>;

    /// Finalize the merge, returning the built configuration.
    ///
    /// # Errors
    ///
    /// Returns an [`crate::OrthoError`] when the accumulated state cannot be
    /// transformed into the final configuration.
    fn finish(self) -> OrthoResult<Self::Output>;
}

/// Overlay `layer` onto `target`, updating `target` in place.
///
/// Behaviour:
/// - When merging an object into a non-object target, target is initialized to
///   `{}` first.
/// - Objects are merged recursively (keys are added or overwritten, and nested
///   objects are overlaid).
/// - Arrays and scalars replace `target` wholesale (no deep merge for arrays).
///
/// # Examples
///
/// ```rust
/// use ortho_config::declarative::merge_value;
/// use serde_json::json;
///
/// let mut acc = json!({"a": 1, "b": {"x": 1}});
/// merge_value(&mut acc, json!({"b": {"y": 2}, "c": 3}));
/// assert_eq!(acc, json!({"a": 1, "b": {"x": 1, "y": 2}, "c": 3}));
///
/// // Arrays replace existing values.
/// merge_value(&mut acc, json!({"b": [1, 2, 3]}));
/// assert_eq!(acc["b"], json!([1, 2, 3]));
/// ```
pub fn merge_value(target: &mut Value, layer: Value) {
    match layer {
        Value::Object(map) => merge_object(target, map),
        _ => *target = layer,
    }
}

/// Remove accumulated spellings that an incoming layer supersedes.
///
/// Serde accepts a field under its canonical key or any declared
/// `#[serde(alias = "...")]`, but the merge overlays JSON objects by key, so a
/// lower layer's spelling and a higher layer's other spelling would both
/// survive and Serde would reject the result as a duplicate field. The highest
/// layer that supplies the field determines the spelling the merged document
/// carries, and every other accepted spelling is removed from `accumulated`
/// before the layer is merged. The user's spelling is therefore preserved for
/// diagnostics rather than rewritten.
///
/// Nothing is removed when `layer` supplies no accepted spelling, supplies the
/// canonical key beside an alias, or supplies several aliases: those inputs
/// are genuinely ambiguous, and Serde's own duplicate-field detection reports
/// them.
///
/// # Examples
///
/// ```rust
/// use ortho_config::declarative::supersede_alias_spellings;
/// use serde_json::{Map, Value, json};
///
/// let mut accumulated = json!({"service_port": 443});
/// let layer = json!({"port": 8443});
/// let layer = layer.as_object().expect("an object literal");
/// supersede_alias_spellings(&mut accumulated, layer, "service_port", &["port"]);
/// assert_eq!(accumulated, json!({"service_port": 443}));
/// ```
pub fn supersede_alias_spellings(
    accumulated: &mut Value,
    layer: &Map<String, Value>,
    canonical: &str,
    aliases: &[&str],
) {
    let Some(spelling) = supplied_spelling(layer, canonical, aliases) else {
        return;
    };
    let Some(entries) = accumulated.as_object_mut() else {
        return;
    };
    entries.remove(canonical);
    for alias in aliases {
        if *alias != spelling {
            entries.remove(*alias);
        }
    }
}

/// The one accepted spelling `layer` supplies for a field, when unambiguous.
///
/// Returns `None` when the layer supplies no accepted spelling, both the
/// canonical key and an alias, or more than one alias; the merge then leaves
/// the accumulated value alone and Serde reports the duplicate.
fn supplied_spelling<'a>(
    layer: &Map<String, Value>,
    canonical: &'a str,
    aliases: &'a [&'a str],
) -> Option<&'a str> {
    let mut present = aliases
        .iter()
        .copied()
        .filter(|alias| layer.contains_key(*alias));
    let first_alias = present.next();
    if present.next().is_some() {
        return None;
    }
    if layer.contains_key(canonical) {
        return first_alias.is_none().then_some(canonical);
    }
    first_alias
}

/// Merge the provided JSON object `map` into `target`.
///
/// Behaviour mirrors [`merge_value`]: non-object targets are converted to empty
/// objects, nested objects merge recursively, and other types replace existing
/// entries. Library users normally experience these semantics via
/// [`merge_value`]; the example below demonstrates the helper's behaviour using
/// that public entrypoint so the doctest compiles against the crate surface.
///
/// # Examples
///
/// ```rust
/// use ortho_config::declarative::merge_value;
/// use serde_json::json;
///
/// let mut target = json!({"greeting": "hi"});
/// merge_value(&mut target, json!({"audience": "world"}));
/// assert_eq!(target, json!({"greeting": "hi", "audience": "world"}));
///
/// // Nested objects merge recursively.
/// merge_value(
///     &mut target,
///     json!({"nested": {"emphasis": "wave"}}),
/// );
/// assert_eq!(target["nested"], json!({"emphasis": "wave"}));
/// ```
fn merge_object(target: &mut Value, map: Map<String, Value>) {
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }

    let Some(target_map) = target.as_object_mut() else {
        return;
    };

    for (key, value) in map {
        match target_map.get_mut(&key) {
            Some(existing) => merge_value(existing, value),
            None => {
                target_map.insert(key, value);
            }
        }
    }
}

#[cfg(test)]
mod alias_tests {
    //! Unit coverage for the alias supersession rule.

    use super::supersede_alias_spellings;
    use rstest::rstest;
    use serde_json::{Map, Value, json};

    /// Borrow a JSON literal as an object map.
    fn object(value: &Value) -> &Map<String, Value> {
        value.as_object().expect("an object literal")
    }

    #[rstest]
    #[case::higher_alias_supersedes_canonical(
        json!({"service_port": 443}),
        json!({"port": 8443}),
        &["port"],
        json!({})
    )]
    #[case::higher_canonical_key_supersedes_alias(
        json!({"port": 8443}),
        json!({"service_port": 443}),
        &["port"],
        json!({})
    )]
    #[case::a_layer_without_a_spelling_removes_nothing(
        json!({"port": 8443}),
        json!({"mode": "fast"}),
        &["port"],
        json!({"port": 8443})
    )]
    #[case::an_ambiguous_canonical_and_alias_removes_nothing(
        json!({"service_port": 443}),
        json!({"service_port": 8443, "port": 9000}),
        &["port"],
        json!({"service_port": 443})
    )]
    #[case::several_aliases_in_one_layer_remove_nothing(
        json!({"service_port": 443}),
        json!({"port": 8443, "old_port": 9000}),
        &["port", "old_port"],
        json!({"service_port": 443})
    )]
    #[case::a_non_object_accumulator_is_ignored(
        Value::Null,
        json!({"port": 8443}),
        &["port"],
        Value::Null
    )]
    fn supersession_outcomes(
        #[case] accumulated: Value,
        #[case] layer: Value,
        #[case] aliases: &[&str],
        #[case] expected: Value,
    ) {
        let mut state = accumulated;
        supersede_alias_spellings(&mut state, object(&layer), "service_port", aliases);
        assert_eq!(
            state, expected,
            "the accumulator must hold only the spellings the rule leaves"
        );
    }
}
