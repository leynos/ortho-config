//! Event capture shared by the locale-resolver telemetry tests.
//!
//! The shared `tracing_capture` helper records fields but neither levels nor
//! spans, and the locale events must be checked for all three: the exact
//! sequence and level, the closed field vocabulary, and the absence of input
//! text anywhere in a capture. Keeping the harness here also keeps each test
//! module within the repository's file-size limit.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tracing::Level;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::Context;
use tracing_subscriber::prelude::*;
use tracing_subscriber::{Layer, Registry};

/// One captured event, reduced to its level and recorded fields.
#[derive(Debug, Clone)]
pub(super) struct CapturedEvent {
    /// Level the event was emitted at.
    level: Level,
    /// Fields recorded on the event.
    fields: BTreeMap<String, String>,
}

impl CapturedEvent {
    /// Return the level the event was emitted at.
    pub(super) const fn level(&self) -> Level {
        self.level
    }

    /// Read a field, or the empty string when the event did not record it.
    pub(super) fn field(&self, name: &str) -> &str {
        self.fields.get(name).map_or("", String::as_str)
    }

    /// Every field name the event recorded.
    pub(super) fn field_names(&self) -> impl Iterator<Item = &str> {
        self.fields.keys().map(String::as_str)
    }
}

/// One captured span, reduced to its name and attributes.
///
/// No suite asserts on an individual attribute because the resolvers must not
/// open spans at all; the leakage check renders the name and values so the
/// fields are read rather than trusted to a derived `Debug`.
#[derive(Debug, Clone)]
pub(super) struct CapturedSpan {
    /// Name declared at the span's callsite.
    name: String,
    /// Attributes recorded when the span was created.
    fields: BTreeMap<String, String>,
}

impl CapturedSpan {
    /// Render the span's name and every attribute value for a leakage check.
    fn rendered(&self) -> String {
        let mut text = self.name.clone();
        for value in self.fields.values() {
            text.push_str(value);
        }
        text
    }
}

/// One event reduced to the closed labels the language suites compare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EventLabel {
    /// Level the event was emitted at.
    pub(super) level: Level,
    /// Value of the `event` field.
    pub(super) event: String,
    /// Value of the `variable` field, or empty when absent.
    pub(super) variable: String,
    /// Value of the `form` or `reason` field, or empty when absent.
    pub(super) detail: String,
}

impl EventLabel {
    /// Describe a boot-decision event, which is always emitted at debug.
    pub(super) fn boot(variable: &str, form: &str) -> Self {
        Self::debug("locale.boot_resolved", variable, form)
    }

    /// Describe an ignored-variable event, which is always emitted at debug.
    pub(super) fn ignored(variable: &str, reason: &str) -> Self {
        Self::debug("locale.variable_ignored", variable, reason)
    }

    /// Build a debug-level label from its three vocabulary members.
    fn debug(event: &str, variable: &str, detail: &str) -> Self {
        Self {
            level: Level::DEBUG,
            event: event.to_owned(),
            variable: variable.to_owned(),
            detail: detail.to_owned(),
        }
    }
}

/// Everything one capture run observed.
#[derive(Default)]
pub(super) struct Captured {
    /// Events in emission order.
    events: Mutex<Vec<CapturedEvent>>,
    /// Spans in creation order.
    spans: Mutex<Vec<CapturedSpan>>,
}

impl Captured {
    /// Return a copy of the events seen so far.
    pub(super) fn events(&self) -> Vec<CapturedEvent> {
        lock(&self.events).clone()
    }

    /// Return a copy of the spans seen so far.
    pub(super) fn spans(&self) -> Vec<CapturedSpan> {
        lock(&self.spans).clone()
    }

    /// Reduce the events to the labels the language suites compare.
    pub(super) fn labels(&self) -> Vec<EventLabel> {
        self.events()
            .into_iter()
            .map(|event| {
                let form = event.field("form");
                let detail = if form.is_empty() {
                    event.field("reason").to_owned()
                } else {
                    form.to_owned()
                };
                EventLabel {
                    level: event.level,
                    event: event.field("event").to_owned(),
                    variable: event.field("variable").to_owned(),
                    detail,
                }
            })
            .collect()
    }
}

/// Lock a capture field, recovering from a poisoned mutex.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Records every event's level and fields, and every span's attributes.
struct CaptureLayer(Arc<Captured>);

impl<S> Layer<S> for CaptureLayer
where
    S: tracing::Subscriber,
{
    /// Capture one event's level and fields.
    fn on_event(&self, event: &tracing::Event<'_>, _context: Context<'_, S>) {
        let mut fields = BTreeMap::new();
        event.record(&mut FieldVisitor {
            fields: &mut fields,
        });
        lock(&self.0.events).push(CapturedEvent {
            level: *event.metadata().level(),
            fields,
        });
    }

    /// Capture one span's name and attributes.
    fn on_new_span(
        &self,
        attributes: &tracing::span::Attributes<'_>,
        _id: &tracing::span::Id,
        _context: Context<'_, S>,
    ) {
        let mut fields = BTreeMap::new();
        attributes.record(&mut FieldVisitor {
            fields: &mut fields,
        });
        lock(&self.0.spans).push(CapturedSpan {
            name: attributes.metadata().name().to_owned(),
            fields,
        });
    }
}

/// Collects field values as rendered text.
struct FieldVisitor<'fields> {
    /// Destination map for the recorded fields.
    fields: &'fields mut BTreeMap<String, String>,
}

impl Visit for FieldVisitor<'_> {
    /// Record a string-valued field verbatim.
    fn record_str(&mut self, field: &Field, value: &str) {
        self.fields
            .insert(field.name().to_owned(), value.to_owned());
    }

    /// Record any other field through its debug rendering.
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.fields
            .insert(field.name().to_owned(), format!("{value:?}"));
    }
}

/// Run `action` under a capture layer and return what it observed.
pub(super) fn capture_during<R>(action: impl FnOnce() -> R) -> (R, Arc<Captured>) {
    let captured = Arc::new(Captured::default());
    let subscriber = Registry::default().with(CaptureLayer(Arc::clone(&captured)));
    let result = tracing::subscriber::with_default(subscriber, action);
    (result, captured)
}

/// Run `action` under a permissive subscriber and discard what it records.
///
/// `tracing` caches each event callsite's interest the first time the callsite
/// is reached. A test that reaches an event without a subscriber would cache
/// the callsite as disabled for the whole process, silently blinding later
/// captures. Every test that exercises event-emitting code therefore runs it
/// through this helper, even when it asserts nothing about events.
pub(super) fn allow_events<R>(action: impl FnOnce() -> R) -> R {
    capture_during(action).0
}

/// Assert that no captured event or span echoes the sensitive text.
pub(super) fn assert_no_input_leaked(captured: &Captured, sensitive: &str) {
    let events = format!("{:?}", captured.events());
    let spans = captured
        .spans()
        .iter()
        .map(CapturedSpan::rendered)
        .collect::<String>();
    assert!(
        !events.contains(sensitive) && !spans.contains(sensitive),
        "no event or span may record the sensitive input text"
    );
}
