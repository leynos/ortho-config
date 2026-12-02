//! Event coverage for the locale resolvers' observability contract.
//!
//! A rejected override is the only locale-resolution event that reports a
//! discarded request, and the text it rejects is user data. These tests
//! capture levels, fields, and span attributes, then compare each event's
//! complete field map with the contract: one warning for an unparsable
//! override, nothing for a valid or blank one, and no capture that echoes the
//! offered text.

use super::capture::{Captured, CapturedEvent, assert_no_input_leaked, capture_during};
use googletest::prelude::{assert_that, eq};
use ortho_config::{
    ConfigLocaleResolver, EnvLocaleResolver, FixedLocaleResolver, LocaleResolver, MapEnv, langid,
};
use pretty_assertions::assert_eq;
use rstest::rstest;
use std::collections::BTreeMap;
use std::sync::Arc;
use tracing::Level;

/// Text that cannot be a language tag, used to trace input leakage.
const SENTINEL: &str = "sentinel!value";

/// The detail a debug-level locale event carries.
#[derive(Debug, Clone, Copy)]
enum Detail<'label> {
    /// A boot decision and the form the deciding value held.
    Boot(&'label str),
    /// An ignored variable and the reason it was ignored.
    Ignored(&'label str),
}

/// One expected event: its level and its complete field map.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ExpectedEvent {
    /// Level the event must be emitted at.
    level: Level,
    /// Every field the event must carry, and nothing else.
    fields: BTreeMap<&'static str, String>,
}

impl ExpectedEvent {
    /// Build an expected event from its level and complete field list.
    fn new(level: Level, fields: &[(&'static str, &str)]) -> Self {
        Self {
            level,
            fields: fields
                .iter()
                .map(|(name, value)| (*name, (*value).to_owned()))
                .collect(),
        }
    }

    /// A debug-level event with one deciding variable and one detail field.
    fn debug(variable: &str, detail: Detail<'_>) -> Self {
        let (name, message, field, value) = match detail {
            Detail::Boot(form) => ("locale.boot_resolved", "boot locale resolved", "form", form),
            Detail::Ignored(reason) => (
                "locale.variable_ignored",
                "locale variable ignored",
                "reason",
                reason,
            ),
        };
        Self::new(
            Level::DEBUG,
            &[
                ("event", name),
                ("message", message),
                ("variable", variable),
                (field, value),
            ],
        )
    }

    /// The rejected-override warning, emitted at warn.
    fn override_rejected() -> Self {
        Self::new(
            Level::WARN,
            &[
                ("event", "locale.override_rejected"),
                ("message", "unparsable locale override ignored"),
            ],
        )
    }

    /// Convert to the pair the comparison uses.
    fn pair(&self) -> (Level, BTreeMap<String, String>) {
        (
            self.level,
            self.fields
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect(),
        )
    }
}

/// Assert the capture's complete event maps, leakage, and spans.
///
/// Comparing the whole map, rather than selected labels or field names, pins
/// the exact vocabulary and rejects any added field, changed message, or
/// changed level. None of the `sensitive` inputs may appear in any field or
/// span, so an accepted value cannot leak through a field the contract allows.
fn assert_events(captured: &Captured, expected: &[ExpectedEvent], sensitive: &[&str]) {
    let actual = captured
        .events()
        .iter()
        .map(|event| (event.level(), event.fields().clone()))
        .collect::<Vec<_>>();
    let expected_maps = expected.iter().map(ExpectedEvent::pair).collect::<Vec<_>>();
    assert_eq!(
        actual, expected_maps,
        "the complete event maps must match the contract"
    );
    for value in sensitive {
        assert_no_input_leaked(captured, value);
    }
    assert!(
        captured.spans().is_empty(),
        "resolvers must not open spans, which would record arguments"
    );
}

/// An unparsable override warns once, keeps the boot locale, and leaks nothing.
#[test]
fn an_unparsable_override_warns_once_without_recording_it() {
    let resolver = FixedLocaleResolver::new(langid!("en-GB"));
    let (merged, captured) = capture_during(|| resolver.merged_locale(Some(SENTINEL)));

    assert_eq!(
        merged,
        langid!("en-GB"),
        "an unparsable override must leave the boot locale in place"
    );
    assert_that!(
        captured.events().first().map(CapturedEvent::level),
        eq(Some(Level::WARN)),
        "a rejected override must warn, not log at another level"
    );
    assert_events(
        &captured,
        &[ExpectedEvent::override_rejected()],
        &[SENTINEL],
    );
}

/// A valid override is not an event: nothing went wrong.
#[test]
fn a_valid_override_emits_no_event() {
    let resolver = FixedLocaleResolver::new(langid!("en-GB"));
    let (merged, captured) = capture_during(|| resolver.merged_locale(Some("fr-CA")));

    assert_eq!(merged, langid!("fr-CA"), "a valid override must be applied");
    assert_events(&captured, &[], &["fr-CA"]);
}

/// A blank or absent override is silent: it is not a rejectable request.
#[test]
fn a_blank_or_absent_override_emits_no_event() {
    let resolver = FixedLocaleResolver::new(langid!("en-GB"));
    let (answers, captured) = capture_during(|| {
        (
            resolver.merged_locale(Some("   ")),
            resolver.merged_locale(None),
        )
    });

    assert_eq!(
        answers,
        (langid!("en-GB"), langid!("en-GB")),
        "a blank override counts as no override"
    );
    assert_events(&captured, &[], &[]);
}

/// A configured resolver still warns once when it falls back to configuration.
#[test]
fn a_configured_resolver_warns_once_and_keeps_the_configured_locale() {
    let primary: Arc<dyn LocaleResolver> = Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
    let resolver = ConfigLocaleResolver::new(primary, Some(langid!("ja")));
    let (merged, captured) = capture_during(|| resolver.merged_locale(Some(SENTINEL)));

    assert_eq!(
        merged,
        langid!("ja"),
        "an unparsable override must not discard the configured locale"
    );
    assert_events(
        &captured,
        &[ExpectedEvent::override_rejected()],
        &[SENTINEL],
    );
}

/// Build an environment resolver over the given named values.
fn environment_resolver(variables: &[(&str, &str)]) -> EnvLocaleResolver {
    let mut env = MapEnv::new();
    for (name, value) in variables {
        env.insert(*name, value);
    }
    EnvLocaleResolver::new(Arc::new(env))
}

/// The boot event names the deciding variable and the form it took.
#[test]
fn the_boot_event_names_the_deciding_variable_and_form() {
    let (locale, captured) =
        capture_during(|| environment_resolver(&[("LANG", "ja_JP.UTF-8")]).boot_locale());

    assert_eq!(locale, langid!("ja-JP"), "the tag must be normalized");
    assert_events(
        &captured,
        &[ExpectedEvent::debug("LANG", Detail::Boot("tag"))],
        &["ja_JP.UTF-8"],
    );
}

/// A portable variable decides, and the event says which form it held.
#[test]
fn a_portable_variable_decides_and_is_reported_as_portable() {
    let (locale, captured) = capture_during(|| {
        environment_resolver(&[("LC_ALL", "C.UTF-8"), ("LANG", "ja_JP.UTF-8")]).boot_locale()
    });

    assert_eq!(
        locale,
        langid!("en-US"),
        "the portable name must shadow every later variable"
    );
    assert_events(
        &captured,
        &[ExpectedEvent::debug("LC_ALL", Detail::Boot("portable"))],
        &["C.UTF-8", "ja_JP.UTF-8"],
    );
}

/// An empty or blank variable asked for nothing, so it is not reported.
#[test]
fn an_empty_or_blank_variable_is_not_reported() {
    let (locale, captured) = capture_during(|| {
        environment_resolver(&[("LC_ALL", ""), ("LC_MESSAGES", "   "), ("LANG", "ja")])
            .boot_locale()
    });

    assert_eq!(locale, langid!("ja"), "LANG must still decide");
    assert_events(
        &captured,
        &[ExpectedEvent::debug("LANG", Detail::Boot("tag"))],
        &["ja"],
    );
}

/// The fallback event names no variable and reports the fallback form.
#[test]
fn the_fallback_event_names_no_variable() {
    let (locale, captured) = capture_during(|| environment_resolver(&[]).boot_locale());

    assert_eq!(locale, langid!("en-US"), "the fallback locale is English");
    assert_events(
        &captured,
        &[ExpectedEvent::debug("none", Detail::Boot("fallback"))],
        &[],
    );
}

/// A non-Unicode value is reported as such, never decoded lossily.
#[cfg(any(unix, windows))]
#[test]
fn a_non_unicode_variable_is_reported_as_non_unicode() {
    let (locale, captured) = capture_during(|| {
        let mut env = MapEnv::new().with_var("LANG", "ja-JP");
        env.insert("LC_MESSAGES", super::non_unicode_value());
        EnvLocaleResolver::new(Arc::new(env)).boot_locale()
    });

    assert_eq!(locale, langid!("ja-JP"), "LANG must decide");
    assert_events(
        &captured,
        &[
            ExpectedEvent::debug("LC_MESSAGES", Detail::Ignored("non_unicode")),
            ExpectedEvent::debug("LANG", Detail::Boot("tag")),
        ],
        &["ja-JP"],
    );
}

/// An unrecognized variable is reported, never recorded, and the next decides.
#[rstest]
#[case::plain("12345")]
#[case::sensitive(SENTINEL)]
fn an_unrecognized_variable_is_reported_and_never_recorded(#[case] value: &str) {
    let (locale, captured) = capture_during(|| {
        environment_resolver(&[("LC_ALL", value), ("LANG", "ja-JP")]).boot_locale()
    });

    assert_eq!(locale, langid!("ja-JP"), "LANG must decide after LC_ALL");
    assert_events(
        &captured,
        &[
            ExpectedEvent::debug("LC_ALL", Detail::Ignored("unrecognized")),
            ExpectedEvent::debug("LANG", Detail::Boot("tag")),
        ],
        &[value, "ja-JP"],
    );
}
