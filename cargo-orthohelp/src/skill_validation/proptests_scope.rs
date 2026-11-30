//! Property tests that the shared exception matcher preserves the validator's
//! original behaviour.
//!
//! `ExceptionScope` replaced two private helpers in `skill_validation`. The
//! refactor is only safe if every input the old helpers answered still gets the
//! same answer, so the oracle below restates those helpers independently:
//! a `flag` name compares after stripping leading dashes, a `verb` name compares
//! exactly, and a scope matches when it is absent or equal to the path joined
//! with single spaces.
//!
//! The comparison is not vacuous by construction: [`both_verdicts_are_reachable`]
//! shows at least one generated shape the oracle accepts and one it rejects, so
//! a matcher that always answered `true` or always answered `false` would fail
//! it before the property could pass.

use proptest::collection::vec;
use proptest::prelude::*;

use ortho_config::agent_context::PolicyException as WireException;

use crate::policy::ExceptionScope;
use crate::policy::config::{ExceptionKind, PolicyException};

/// Returns whether a typed kind admits a name, under the pre-refactor rule.
fn oracle_names_match(kind: ExceptionKind, exception_name: &str, observed: &str) -> bool {
    match kind {
        ExceptionKind::Flag => {
            exception_name.trim_start_matches('-') == observed.trim_start_matches('-')
        }
        ExceptionKind::Verb => exception_name == observed,
    }
}

/// Returns whether an exception's scope admits a path, under the old rule.
fn oracle_scope_matches(command_path: Option<&str>, path: &[String]) -> bool {
    command_path.is_none_or(|scope| scope == path.join(" "))
}

/// Restates the validator's old `allows` over configured exceptions.
fn oracle_allows(
    exceptions: &[PolicyException],
    kind: ExceptionKind,
    name: &str,
    path: &[String],
) -> bool {
    exceptions.iter().any(|exception| {
        exception.kind == kind
            && oracle_names_match(kind, &exception.name, name)
            && oracle_scope_matches(exception.command_path.as_deref(), path)
    })
}

/// Builds a configured exception from generated parts.
fn build_exception(
    kind: ExceptionKind,
    name: String,
    command_path: Option<String>,
) -> PolicyException {
    PolicyException {
        kind,
        name,
        reason: "generated".to_owned(),
        command_path,
    }
}

/// Generates a flag-ish or verb-ish name, with and without dash prefixes.
fn any_name() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("json".to_owned()),
        Just("--json".to_owned()),
        Just("---json".to_owned()),
        Just("get".to_owned()),
        Just("-get".to_owned()),
        Just(String::new()),
        "[a-z][a-z0-9-]{0,10}".prop_map(String::from),
        "--[a-z][a-z0-9-]{0,10}".prop_map(String::from),
    ]
}

/// Generates a command path of zero to three simple segments.
fn any_path() -> impl Strategy<Value = Vec<String>> {
    vec("[a-z][a-z0-9]{0,6}".prop_map(String::from), 0..=3)
}

/// Generates a scope, which may be undashed, absent, or unlike any path.
fn any_scope() -> impl Strategy<Value = Option<String>> {
    prop_oneof![
        Just(None),
        Just(Some("tool".to_owned())),
        Just(Some("tool alpha".to_owned())),
        Just(Some("unrelated".to_owned())),
        Just(Some(String::new())),
        any_path().prop_map(|path| Some(path.join(" "))),
    ]
}

/// Generates one configured exception.
fn any_exception() -> impl Strategy<Value = PolicyException> {
    (any_exception_kind(), any_name(), any_scope())
        .prop_map(|(kind, name, scope)| build_exception(kind, name, scope))
}

/// Generates either exception kind.
fn any_exception_kind() -> impl Strategy<Value = ExceptionKind> {
    prop_oneof![Just(ExceptionKind::Verb), Just(ExceptionKind::Flag)]
}

/// Generates a wire kind string, including one no consumer recognizes.
fn any_wire_kind() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("flag".to_owned()),
        Just("verb".to_owned()),
        Just("subcommand".to_owned()),
    ]
}

proptest! {
    /// The shared matcher answers exactly what the old validator helpers did.
    #[test]
    fn covers_matches_the_original_validator_rule(
        exceptions in vec(any_exception(), 0..4),
        kind in any_exception_kind(),
        name in any_name(),
        path in any_path(),
    ) {
        let expected = oracle_allows(&exceptions, kind, &name, &path);
        let actual = exceptions
            .iter()
            .any(|exception| ExceptionScope::from(exception).covers(kind, &name, &path));

        prop_assert_eq!(actual, expected, "matcher disagreed on {:?} {:?} {:?}", kind, name, path);
    }

    /// A wire exception matches under the same rule when its kind is known.
    #[test]
    fn wire_scope_agrees_with_the_typed_rule(
        kind in any_wire_kind(),
        name in any_name(),
        scope in any_scope(),
        observed_kind in any_exception_kind(),
        observed in any_name(),
        path in any_path(),
    ) {
        let wire = WireException {
            kind: kind.clone(),
            name: name.clone(),
            command_path: scope.clone(),
        };
        let observed_path_ok = oracle_scope_matches(scope.as_deref(), &path);

        let scope_from_wire = ExceptionScope::from_wire(&wire);
        match kind.as_str() {
            "flag" | "verb" => {
                let typed = if kind == "flag" { ExceptionKind::Flag } else { ExceptionKind::Verb };
                let expected = typed == observed_kind
                    && oracle_names_match(typed, &name, &observed)
                    && observed_path_ok;
                let actual = scope_from_wire
                    .is_some_and(|wire_scope| wire_scope.covers(observed_kind, &observed, &path));
                prop_assert_eq!(actual, expected, "wire matcher disagreed");
            }
            _ => prop_assert!(
                scope_from_wire.is_none(),
                "an unrecognized wire kind must yield no scope"
            ),
        }
    }
}

/// The generated shapes reach both verdicts, so agreement is not vacuous.
#[test]
fn both_verdicts_are_reachable() {
    let covered = build_exception(ExceptionKind::Flag, "--no-emoji".to_owned(), None);
    let uncovered = build_exception(
        ExceptionKind::Verb,
        "get".to_owned(),
        Some("demo render".to_owned()),
    );
    let path = vec!["demo".to_owned()];

    assert!(
        ExceptionScope::from(&covered).covers(ExceptionKind::Flag, "no-emoji", &path),
        "an unscoped flag exception should cover its own flag"
    );
    assert!(
        !ExceptionScope::from(&uncovered).covers(ExceptionKind::Verb, "get", &path),
        "a scoped verb exception should not cover another path"
    );
    assert!(
        !ExceptionScope::from(&covered).covers(ExceptionKind::Verb, "no-emoji", &path),
        "a flag exception should not cover a verb"
    );
}
