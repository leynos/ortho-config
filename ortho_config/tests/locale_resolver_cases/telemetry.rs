//! Event coverage for the locale resolvers' observability contract.
//!
//! A rejected override is the only locale-resolution event that reports a
//! discarded request, and the text it rejects is user data. These tests
//! capture levels, fields, and span attributes, then assert the exact event
//! set: one warning for an unparsable override, nothing for a valid or blank
//! one, and no capture that echoes the offered text.

use super::capture::{Captured, EventLabel, assert_no_input_leaked, capture_during};
use googletest::prelude::{assert_that, eq};
use ortho_config::{
    ConfigLocaleResolver, EnvLocaleResolver, FixedLocaleResolver, LocaleResolver, MapEnv, langid,
};
use pretty_assertions::assert_eq;
use rstest::rstest;
use std::sync::Arc;
use tracing::Level;

/// Text that cannot be a language tag, used to trace input leakage.
const SENTINEL: &str = "sentinel!value";

/// Field names a locale-resolution event may carry.
const ALLOWED_EVENT_FIELDS: &[&str] = &["event", "message", "variable", "form", "reason"];

/// Event names an emitted event may use.
const EVENT_NAMES: &[&str] = &[
    "locale.boot_resolved",
    "locale.variable_ignored",
    "locale.override_rejected",
];

/// Fixed message texts an emitted event may use.
const EVENT_MESSAGES: &[&str] = &[
    "boot locale resolved",
    "locale variable ignored",
    "unparsable locale override ignored",
];

/// Assert every captured event uses only the closed name and value vocabulary.
///
/// Field names alone are not enough: a regression could reuse an allowed name
/// for a value that carries input text. Each value is therefore checked against
/// the closed set for its field.
fn assert_closed_field_vocabulary(events: &[super::capture::CapturedEvent]) {
    for event in events {
        let unexpected = event
            .field_names()
            .filter(|name| !ALLOWED_EVENT_FIELDS.contains(name))
            .collect::<Vec<_>>();
        assert!(
            unexpected.is_empty(),
            "the event carries fields outside its closed vocabulary: {unexpected:?}"
        );

        let name = event.field("event");
        assert!(
            EVENT_NAMES.contains(&name),
            "the event name is outside its closed vocabulary: {name:?}"
        );
        let message = event.field("message").trim_matches('"');
        assert!(
            EVENT_MESSAGES.contains(&message),
            "the event message is outside its closed vocabulary: {message:?}"
        );
        let variable = event.field("variable");
        if name != "locale.override_rejected" {
            assert!(
                EVENT_VARIABLES.contains(&variable),
                "the event variable is outside its closed vocabulary: {variable:?}"
            );
        }
        let form = event.field("form");
        if !form.is_empty() {
            assert!(
                EVENT_DETAILS.contains(&form),
                "the event form is outside its closed vocabulary: {form:?}"
            );
        }
        let reason = event.field("reason");
        if !reason.is_empty() {
            assert!(
                EVENT_DETAILS.contains(&reason),
                "the event reason is outside its closed vocabulary: {reason:?}"
            );
        }
    }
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

    let events = captured.events();
    assert_eq!(
        events.len(),
        1,
        "exactly one warning is expected per rejected override, got {events:?}"
    );
    assert_that!(
        events.first().map(super::capture::CapturedEvent::level),
        eq(Some(Level::WARN)),
        "a rejected override must warn, not log at another level"
    );
    assert_that!(
        events.first().map(|event| event.field("event")),
        eq(Some("locale.override_rejected")),
        "the warning must be the documented rejected-override event"
    );
    assert_closed_field_vocabulary(&events);
    assert!(
        captured.spans().is_empty(),
        "resolvers must not open spans, which would record arguments"
    );
    assert_no_input_leaked(&captured, SENTINEL);
}

/// A valid override is not an event: nothing went wrong.
#[test]
fn a_valid_override_emits_no_event() {
    let resolver = FixedLocaleResolver::new(langid!("en-GB"));
    let (merged, captured) = capture_during(|| resolver.merged_locale(Some("fr-CA")));

    assert_eq!(merged, langid!("fr-CA"), "a valid override must be applied");
    assert!(
        captured.events().is_empty(),
        "a valid override is not worth an event, got {:?}",
        captured.events()
    );
    assert!(captured.spans().is_empty(), "resolvers must not open spans");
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
    assert!(
        captured.events().is_empty(),
        "a blank or absent override must not be reported, got {:?}",
        captured.events()
    );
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
    let events = captured.events();
    assert_eq!(
        events.len(),
        1,
        "the rejection must be reported exactly once, got {events:?}"
    );
    assert_that!(
        events.first().map(|event| event.field("event")),
        eq(Some("locale.override_rejected")),
        "the warning must be the documented rejected-override event"
    );
    assert_closed_field_vocabulary(&events);
    assert_no_input_leaked(&captured, SENTINEL);
}

/// Variables an event may name, including the no-variable fallback label.
const EVENT_VARIABLES: &[&str] = &["LC_ALL", "LC_MESSAGES", "LANG", "none"];

/// Detail labels an event may carry as a form or a reason.
const EVENT_DETAILS: &[&str] = &["tag", "portable", "fallback", "non_unicode", "unrecognized"];

/// Build an environment resolver over the given named values.
fn environment_resolver(variables: &[(&str, &str)]) -> EnvLocaleResolver {
    let mut env = MapEnv::new();
    for (name, value) in variables {
        env.insert(*name, value);
    }
    EnvLocaleResolver::new(Arc::new(env))
}

/// Assert the capture holds exactly the expected events and nothing else.
///
/// The whole capture is checked, not only the reduced labels: every field name
/// must belong to the closed vocabulary, and none of the `sensitive` inputs may
/// appear in any field or span, so an accepted value cannot leak through a new
/// field.
fn assert_events(captured: &Captured, expected: &[EventLabel], sensitive: &[&str]) {
    let actual = captured.labels();
    assert_eq!(
        actual,
        expected.to_vec(),
        "the event sequence must match the contract"
    );
    for label in &actual {
        assert!(
            EVENT_VARIABLES.contains(&label.variable.as_str()),
            "the event named a variable outside the closed vocabulary: {:?}",
            label.variable
        );
        assert!(
            EVENT_DETAILS.contains(&label.detail.as_str()),
            "the event carried a detail outside the closed vocabulary: {:?}",
            label.detail
        );
    }
    assert_closed_field_vocabulary(&captured.events());
    for value in sensitive {
        assert_no_input_leaked(captured, value);
    }
    assert!(
        captured.spans().is_empty(),
        "resolvers must not open spans, which would record arguments"
    );
}

/// The boot event names the deciding variable and the form it took.
#[test]
fn the_boot_event_names_the_deciding_variable_and_form() {
    let (locale, captured) =
        capture_during(|| environment_resolver(&[("LANG", "ja_JP.UTF-8")]).boot_locale());

    assert_eq!(locale, langid!("ja-JP"), "the tag must be normalized");
    assert_events(
        &captured,
        &[EventLabel::boot("LANG", "tag")],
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
        &[EventLabel::boot("LC_ALL", "portable")],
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
    assert_events(&captured, &[EventLabel::boot("LANG", "tag")], &["ja"]);
}

/// The fallback event names no variable and reports the fallback form.
#[test]
fn the_fallback_event_names_no_variable() {
    let (locale, captured) = capture_during(|| environment_resolver(&[]).boot_locale());

    assert_eq!(locale, langid!("en-US"), "the fallback locale is English");
    assert_events(&captured, &[EventLabel::boot("none", "fallback")], &[]);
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
            EventLabel::ignored("LC_MESSAGES", "non_unicode"),
            EventLabel::boot("LANG", "tag"),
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
            EventLabel::ignored("LC_ALL", "unrecognized"),
            EventLabel::boot("LANG", "tag"),
        ],
        &[value, "ja-JP"],
    );
}
