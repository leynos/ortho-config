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

#[rstest]
fn a_global_exception_covers_every_path() {
    let configured = exception(ExceptionKind::Verb, "info", None);
    let scope = ExceptionScope::from(&configured);

    assert!(
        scope.covers(ExceptionKind::Verb, "info", &path(&["tool", "info"])),
        "a global exception must cover a nested command"
    );
    assert!(
        scope.covers(ExceptionKind::Verb, "info", &path(&["info"])),
        "a global exception must cover the root spellings too"
    );
}

#[rstest]
fn a_scoped_exception_covers_only_its_exact_path() {
    let configured = exception(ExceptionKind::Verb, "info", Some("widgets info"));
    let scope = ExceptionScope::from(&configured);

    assert!(
        scope.covers(ExceptionKind::Verb, "info", &path(&["widgets", "info"])),
        "the exception must cover the path it names"
    );
    assert!(
        !scope.covers(ExceptionKind::Verb, "info", &path(&["gadgets", "info"])),
        "a sibling command must stay uncovered"
    );
    assert!(
        !scope.covers(ExceptionKind::Verb, "info", &path(&["widgets"])),
        "a path the scope merely prefixes must stay uncovered"
    );
    assert!(
        !scope.covers(
            ExceptionKind::Verb,
            "info",
            &path(&["outer", "widgets", "info"])
        ),
        "a longer path that ends with the scope must stay uncovered"
    );
}

#[rstest]
fn the_kind_must_match() {
    let configured = exception(ExceptionKind::Flag, "--format", None);
    let scope = ExceptionScope::from(&configured);

    assert!(
        scope.covers(ExceptionKind::Flag, "--format", &path(&["tool", "export"])),
        "the flag exception must cover a flag finding"
    );
    assert!(
        !scope.covers(ExceptionKind::Verb, "format", &path(&["tool", "export"])),
        "a flag exception must never silence a verb finding"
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
fn verb_names_compare_exactly() {
    let configured = exception(ExceptionKind::Verb, "info", None);
    let scope = ExceptionScope::from(&configured);

    assert!(
        !scope.covers(ExceptionKind::Verb, "-info", &path(&["tool", "info"])),
        "a verb exception must not strip dashes"
    );
    assert!(
        !scope.covers(ExceptionKind::Verb, "Info", &path(&["tool", "info"])),
        "verb names are case-sensitive"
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
