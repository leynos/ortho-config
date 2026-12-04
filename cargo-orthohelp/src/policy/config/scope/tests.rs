//! Tests for the shared exception matcher.
//!
//! Every consumer converts to [`ExceptionScope`] and asks [`covers`], so these
//! cases are the single statement of what an exception means. The wire cases
//! cover the forward-tolerance contract: an unknown kind must be inert rather
//! than absent or over-broad.

use super::*;
use ortho_config::agent_context::PolicyException as WireException;
use rstest::rstest;

/// Builds a configured exception with the supplied scope.
fn exception(kind: ExceptionKind, name: &str, command_path: Option<&str>) -> PolicyException {
    PolicyException {
        kind,
        name: name.to_owned(),
        reason: "test exception".to_owned(),
        command_path: command_path.map(str::to_owned),
    }
}

/// Builds a wire exception with the supplied kind string.
fn wire(kind: &str, name: &str, command_path: Option<&str>) -> WireException {
    WireException {
        kind: kind.to_owned(),
        name: name.to_owned(),
        command_path: command_path.map(str::to_owned),
    }
}

/// Builds a path from string segments.
fn path(segments: &[&str]) -> Vec<String> {
    segments
        .iter()
        .map(|segment| (*segment).to_owned())
        .collect()
}

/// One row of the matcher table.
///
/// The table replaces a family of near-identical test functions: each row
/// states only the exception, the observed finding, and the verdict, so the
/// cases stay comparable and a new rule is one row rather than one function.
struct MatcherCase {
    /// Kind named by the exception.
    exception_kind: ExceptionKind,
    /// Name named by the exception.
    exception_name: &'static str,
    /// Scope named by the exception, if any.
    exception_path: Option<&'static str>,
    /// Kind the observed finding carries.
    observed_kind: ExceptionKind,
    /// Name the observed finding carries.
    observed_name: &'static str,
    /// Path the observed finding carries.
    observed_path: &'static [&'static str],
    /// Whether the exception must cover the finding.
    expected: bool,
}

#[rstest]
#[case::global_nested(MatcherCase {
    exception_kind: ExceptionKind::Verb,
    exception_name: "info",
    exception_path: None,
    observed_kind: ExceptionKind::Verb,
    observed_name: "info",
    observed_path: &["tool", "info"],
    expected: true,
})]
#[case::global_root(MatcherCase {
    exception_kind: ExceptionKind::Verb,
    exception_name: "info",
    exception_path: None,
    observed_kind: ExceptionKind::Verb,
    observed_name: "info",
    observed_path: &["info"],
    expected: true,
})]
#[case::scoped_own_path(MatcherCase {
    exception_kind: ExceptionKind::Verb,
    exception_name: "info",
    exception_path: Some("widgets info"),
    observed_kind: ExceptionKind::Verb,
    observed_name: "info",
    observed_path: &["widgets", "info"],
    expected: true,
})]
#[case::scoped_sibling_path(MatcherCase {
    exception_kind: ExceptionKind::Verb,
    exception_name: "info",
    exception_path: Some("widgets info"),
    observed_kind: ExceptionKind::Verb,
    observed_name: "info",
    observed_path: &["gadgets", "info"],
    expected: false,
})]
#[case::scoped_prefix_path(MatcherCase {
    exception_kind: ExceptionKind::Verb,
    exception_name: "info",
    exception_path: Some("widgets info"),
    observed_kind: ExceptionKind::Verb,
    observed_name: "info",
    observed_path: &["widgets"],
    expected: false,
})]
#[case::scoped_longer_path(MatcherCase {
    exception_kind: ExceptionKind::Verb,
    exception_name: "info",
    exception_path: Some("widgets info"),
    observed_kind: ExceptionKind::Verb,
    observed_name: "info",
    observed_path: &["outer", "widgets", "info"],
    expected: false,
})]
#[case::flag_exception_covers_flag(MatcherCase {
    exception_kind: ExceptionKind::Flag,
    exception_name: "--format",
    exception_path: None,
    observed_kind: ExceptionKind::Flag,
    observed_name: "--format",
    observed_path: &["tool", "export"],
    expected: true,
})]
#[case::flag_exception_ignores_verb(MatcherCase {
    exception_kind: ExceptionKind::Flag,
    exception_name: "--format",
    exception_path: None,
    observed_kind: ExceptionKind::Verb,
    observed_name: "format",
    observed_path: &["tool", "export"],
    expected: false,
})]
#[case::verb_name_rejects_leading_dash(MatcherCase {
    exception_kind: ExceptionKind::Verb,
    exception_name: "info",
    exception_path: None,
    observed_kind: ExceptionKind::Verb,
    observed_name: "-info",
    observed_path: &["tool", "info"],
    expected: false,
})]
#[case::verb_name_is_case_sensitive(MatcherCase {
    exception_kind: ExceptionKind::Verb,
    exception_name: "info",
    exception_path: None,
    observed_kind: ExceptionKind::Verb,
    observed_name: "Info",
    observed_path: &["tool", "info"],
    expected: false,
})]
fn the_matcher_decides_each_case(#[case] case: MatcherCase) {
    let configured = exception(
        case.exception_kind,
        case.exception_name,
        case.exception_path,
    );
    let observed = path(case.observed_path);

    assert_eq!(
        ExceptionScope::from(&configured)
            .covers(case.observed_kind, case.observed_name, &observed,),
        case.expected,
        "{} exception `{}` scoped {:?} against {:?} `{}` on {:?}",
        if case.expected {
            "expected"
        } else {
            "unexpected"
        },
        case.exception_name,
        case.exception_path,
        case.observed_kind,
        case.observed_name,
        case.observed_path,
    );
}

#[rstest]
#[case("--format")]
#[case("-format")]
#[case("---format")]
#[case("format")]
fn flag_names_ignore_every_leading_dash(#[case] exception_name: &str) {
    let configured = exception(ExceptionKind::Flag, exception_name, None);
    let scope = ExceptionScope::from(&configured);

    assert!(
        scope.covers(ExceptionKind::Flag, "format", &path(&["tool", "export"])),
        "`{exception_name}` must cover the bare flag name"
    );
}

#[rstest]
#[case("verb", Some(ExceptionKind::Verb))]
#[case("flag", Some(ExceptionKind::Flag))]
#[case("positional", None)]
#[case("", None)]
fn wire_kinds_are_recognized_or_inert(#[case] kind: &str, #[case] expected: Option<ExceptionKind>) {
    let published = wire(kind, "info", Some("tool info"));
    let scope = ExceptionScope::from_wire(&published);

    assert_eq!(
        scope.map(|resolved| resolved.kind),
        expected,
        "wire kind `{kind}` must map to {expected:?}"
    );
}

#[rstest]
fn a_wire_scope_covers_its_path() {
    let published = wire("verb", "info", Some("tool info"));
    let scope = ExceptionScope::from_wire(&published).expect("a verb kind is recognized");

    assert!(
        scope.covers(ExceptionKind::Verb, "info", &path(&["tool", "info"])),
        "the wire scope must cover the path it names"
    );
    assert!(
        !scope.covers(ExceptionKind::Verb, "info", &path(&["tool", "ls"])),
        "the wire scope must not cover a sibling path"
    );
}

#[rstest]
fn a_wire_exception_without_a_scope_is_global() {
    let published = wire("flag", "--force", None);
    let scope = ExceptionScope::from_wire(&published).expect("a flag kind is recognized");

    assert!(
        scope.covers(ExceptionKind::Flag, "force", &path(&["tool", "delete"])),
        "an unscoped wire exception must cover every path"
    );
}

#[rstest]
fn from_and_from_wire_agree_on_the_same_exception() {
    let configured = exception(ExceptionKind::Flag, "--format", Some("tool export"));
    let published = wire("flag", "--format", Some("tool export"));
    let observed = path(&["tool", "export"]);

    assert_eq!(
        ExceptionScope::from(&configured).covers(ExceptionKind::Flag, "format", &observed),
        ExceptionScope::from_wire(&published)
            .expect("a flag kind is recognized")
            .covers(ExceptionKind::Flag, "format", &observed),
        "the configured and wire constructors must agree"
    );
}
