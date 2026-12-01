//! Event coverage for the locale resolvers' observability contract.
//!
//! A rejected override is the only locale-resolution event that reports a
//! discarded request, and the text it rejects is user data. These tests
//! capture levels, fields, and span attributes, then assert the exact event
//! set: one warning for an unparsable override, nothing for a valid or blank
//! one, and no capture that echoes the offered text.

use super::capture::{assert_no_input_leaked, capture_during};
use googletest::prelude::{assert_that, eq};
use ortho_config::{ConfigLocaleResolver, FixedLocaleResolver, LocaleResolver, langid};
use pretty_assertions::assert_eq;
use std::sync::Arc;
use tracing::Level;

/// Text that cannot be a language tag, used to trace input leakage.
const SENTINEL: &str = "sentinel!value";

/// Field names a locale-resolution event may carry.
const ALLOWED_EVENT_FIELDS: &[&str] = &["event", "message", "variable", "form", "reason"];

/// Assert every captured event uses only the closed field vocabulary.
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
