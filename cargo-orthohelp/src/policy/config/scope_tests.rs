//! Tests for `ExceptionScope`, the shared exception matcher.
//!
//! The cases cover the rules the skill validator used before the matcher was
//! extracted: name comparison per kind, scope equality against the joined
//! path, and the wire form's tolerance of an unknown kind.

use rstest::rstest;

use super::scope::ExceptionScope;
use super::{ExceptionKind, PolicyException};

/// Builds a configured exception with the supplied shape.
fn exception(kind: ExceptionKind, name: &str, command_path: Option<&str>) -> PolicyException {
    PolicyException {
        kind,
        name: name.to_owned(),
        reason: "test fixture".to_owned(),
        command_path: command_path.map(str::to_owned),
    }
}

/// Builds the path a scope test matches against.
fn path_of(segments: &[&str]) -> Vec<String> {
    segments
        .iter()
        .map(|segment| (*segment).to_owned())
        .collect()
}

/// An exception with no scope covers the named item on every command.
#[rstest]
fn unscoped_exception_covers_every_path() {
    let exception = exception(ExceptionKind::Flag, "--no-emoji", None);
    let scope = ExceptionScope::from(&exception);

    assert!(
        scope.covers(ExceptionKind::Flag, "no-emoji", &path_of(&["demo"])),
        "an unscoped exception covers the root command"
    );
    assert!(
        scope.covers(
            ExceptionKind::Flag,
            "no-emoji",
            &path_of(&["demo", "render"])
        ),
        "an unscoped exception covers a nested command"
    );
}

/// A scoped exception covers exactly the path it names.
#[rstest]
fn scoped_exception_covers_only_its_path() {
    let exception = exception(ExceptionKind::Flag, "--no-emoji", Some("demo render"));
    let scope = ExceptionScope::from(&exception);

    assert!(
        scope.covers(
            ExceptionKind::Flag,
            "no-emoji",
            &path_of(&["demo", "render"])
        ),
        "the declared scope is covered"
    );
    assert!(
        !scope.covers(ExceptionKind::Flag, "no-emoji", &path_of(&["demo"])),
        "a shorter path is not covered"
    );
    assert!(
        !scope.covers(
            ExceptionKind::Flag,
            "no-emoji",
            &path_of(&["demo", "render", "deep"])
        ),
        "a longer path is not covered"
    );
}

/// A scope comparison joins segments with single spaces, so a path containing
/// a space is indistinguishable from two segments; behaviour is preserved
/// deliberately rather than fixed as part of the glossary work.
#[rstest]
fn scope_join_conflates_a_space_with_a_separator() {
    let exception = exception(ExceptionKind::Flag, "no-emoji", Some("demo a b"));
    let scope = ExceptionScope::from(&exception);

    assert!(
        scope.covers(
            ExceptionKind::Flag,
            "no-emoji",
            &path_of(&["demo", "a", "b"])
        ),
        "three segments join to the declared scope"
    );
    assert!(
        scope.covers(ExceptionKind::Flag, "no-emoji", &path_of(&["demo a", "b"])),
        "two segments also join to the declared scope"
    );
}

/// The judged item's kind must equal the exception's kind.
#[rstest]
fn kind_must_match_for_an_exception_to_cover() {
    let exception = exception(ExceptionKind::Verb, "get", None);
    let scope = ExceptionScope::from(&exception);

    assert!(
        !scope.covers(ExceptionKind::Flag, "get", &path_of(&["demo"])),
        "a verb exception covers no flag"
    );
    assert!(
        scope.covers(ExceptionKind::Verb, "get", &path_of(&["demo"])),
        "a verb exception covers its own kind"
    );
}

/// Flag names tolerate dash prefixes on either side; verb names do not.
#[rstest]
#[case("--no-emoji", "no-emoji")]
#[case("no-emoji", "--no-emoji")]
#[case("---no-emoji", "no-emoji")]
fn flag_name_matching_strips_every_leading_dash(#[case] declared: &str, #[case] observed: &str) {
    let exception = exception(ExceptionKind::Flag, declared, None);
    let scope = ExceptionScope::from(&exception);

    assert!(
        scope.covers(ExceptionKind::Flag, observed, &path_of(&["demo"])),
        "declared `{declared}` should cover observed `{observed}`"
    );
}

/// A verb name compares exactly, so a dash-prefixed name covers nothing.
#[rstest]
fn verb_name_matching_is_exact() {
    let exception = exception(ExceptionKind::Verb, "-get", None);
    let scope = ExceptionScope::from(&exception);

    assert!(
        !scope.covers(ExceptionKind::Verb, "get", &path_of(&["demo"])),
        "a verb name is not normalized"
    );
}

/// An unrecognized wire kind covers nothing rather than failing the report.
#[rstest]
fn unknown_wire_kind_yields_no_scope() {
    let wire = ortho_config::agent_context::PolicyException {
        kind: "subcommand".to_owned(),
        name: "--quiet".to_owned(),
        command_path: None,
    };

    assert!(
        ExceptionScope::from_wire(&wire).is_none(),
        "an unknown wire kind must not match"
    );

    let known = ortho_config::agent_context::PolicyException {
        kind: "flag".to_owned(),
        ..wire
    };
    let scope = ExceptionScope::from_wire(&known).expect("`flag` is a recognized wire kind");
    assert!(
        scope.covers(ExceptionKind::Flag, "quiet", &path_of(&["demo"])),
        "a recognized wire kind matches the same way"
    );
}
