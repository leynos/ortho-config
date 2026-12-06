//! Property test for the shared exception matcher.
//!
//! Lemma L1 of the 7.1.2 plan: moving the matcher into `policy::config` must
//! not change a single verdict. The oracle here restates the deleted
//! `names_match`/`scope_matches` pair rather than sharing it with the
//! production code, so one defect cannot satisfy both sides of the comparison.

use proptest::prelude::*;

use crate::policy::ExceptionScope;
use crate::policy::config::{ExceptionKind, PolicyException};

/// One generated exception-matching case.
#[derive(Debug, Clone)]
struct ExceptionCase {
    /// Kind named by the exception.
    exception_kind: ExceptionKind,
    /// Name named by the exception, possibly with dashes.
    exception_name: String,
    /// Scope named by the exception, if any.
    exception_path: Option<String>,
    /// Kind the observed finding carries.
    observed_kind: ExceptionKind,
    /// Name the observed finding carries.
    observed_name: String,
    /// Path the observed finding carries.
    observed_path: Vec<String>,
}

impl ExceptionCase {
    /// Returns the observed path as the matcher receives it.
    fn observed_path_segments(&self) -> Vec<String> {
        self.observed_path.clone()
    }
}

/// Generates exceptions and observations that reach every branch.
///
/// Names are drawn from a pool that mixes the bare spelling, one and two
/// extra dashes, and a decoy, so the dash-normalization rule is reachable;
/// scopes are drawn from the observed path joined, a decoy path with the same
/// shape, and `None`, so both the matching and the non-matching case occur.
fn exception_case_strategy() -> impl Strategy<Value = ExceptionCase> {
    let path_pool: Vec<Vec<String>> = vec![
        vec!["tool".to_owned(), "info".to_owned()],
        vec!["tool".to_owned(), "ls".to_owned()],
        vec!["widgets".to_owned(), "info".to_owned()],
        vec!["tool".to_owned()],
    ];
    let name_pool = ["info", "format", "--format", "-format", "---format", "json"];
    let scopes: Vec<Option<String>> = std::iter::once(None)
        .chain(path_pool.iter().map(|segments| Some(segments.join(" "))))
        .chain(std::iter::once(Some("tool info".to_owned())))
        .collect();

    (
        0..2usize,
        prop::sample::select(name_pool.to_vec()),
        0..scopes.len(),
        prop::sample::select(path_pool),
        prop::sample::select(name_pool.to_vec()),
        0..2usize,
    )
        .prop_map(
            move |(
                kind_index,
                exception_name,
                scope_index,
                observed_path,
                observed_name,
                observed_kind_index,
            )| {
                ExceptionCase {
                    exception_kind: kind_for(kind_index),
                    exception_name: exception_name.to_owned(),
                    exception_path: scopes.get(scope_index).cloned().unwrap_or_default(),
                    observed_path,
                    observed_name: observed_name.to_owned(),
                    observed_kind: kind_for(observed_kind_index),
                }
            },
        )
}

/// Returns an exception kind for one bit.
fn kind_for(index: usize) -> ExceptionKind {
    if index == 0 {
        ExceptionKind::Verb
    } else {
        ExceptionKind::Flag
    }
}

/// Restates the validator's deleted exception predicate.
///
/// This is the oracle for
/// [`the_shared_matcher_matches_the_original_predicate`] and deliberately
/// shares no code with [`ExceptionScope`].
fn original_predicate(
    exception: &PolicyException,
    kind: ExceptionKind,
    name: &str,
    path: &[String],
) -> bool {
    let names_match = match exception.kind {
        ExceptionKind::Flag => {
            exception.name.trim_start_matches('-') == name.trim_start_matches('-')
        }
        ExceptionKind::Verb => exception.name == name,
    };
    let scope_matches = exception
        .command_path
        .as_deref()
        .is_none_or(|scope| scope == path.join(" "));
    exception.kind == kind && names_match && scope_matches
}

proptest! {
    /// The shared matcher agrees with the validator's original predicate.
    ///
    /// Lemma L1 of the 7.1.2 plan: moving the matcher into `policy::config`
    /// must not change a single verdict. The oracle below is a restatement of
    /// the deleted `names_match`/`scope_matches` pair, kept here rather than
    /// shared with the production code, so one defect cannot satisfy both
    /// sides.
    #[test]
    fn the_shared_matcher_matches_the_original_predicate(
        case in exception_case_strategy(),
    ) {
        let configured = PolicyException {
            kind: case.exception_kind,
            name: case.exception_name.clone(),
            reason: "generated".to_owned(),
            command_path: case.exception_path.clone(),
        };
        let observed_path = case.observed_path_segments();

        prop_assert_eq!(
            ExceptionScope::from(&configured).covers(
                case.observed_kind,
                &case.observed_name,
                &observed_path,
            ),
            original_predicate(
                &configured,
                case.observed_kind,
                &case.observed_name,
                &observed_path,
            ),
        );
    }
}
