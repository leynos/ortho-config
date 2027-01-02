//! Scoped tracing capture for the boot-localizer lifecycle tests.
//!
//! The collector records each event's level and complete field map so tests
//! can compare whole traces, not selected labels. Like the discovery harness,
//! it keeps one registry dispatcher alive for the test binary so parallel
//! captures cannot lower the global maximum level and blind one another.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use tracing::Level;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::Context;
use tracing_subscriber::prelude::*;
use tracing_subscriber::{Layer, Registry};

/// One captured event, reduced to its level and recorded fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CapturedEvent {
    /// Level the event was emitted at.
    level: Level,
    /// Complete field map recorded on the event.
    fields: BTreeMap<String, String>,
}

impl CapturedEvent {
    /// Return the level the event was emitted at.
    #[must_use]
    pub(crate) const fn level(&self) -> Level {
        self.level
    }

    /// Return the complete recorded field map.
    #[must_use]
    pub(crate) const fn fields(&self) -> &BTreeMap<String, String> {
        &self.fields
    }
}

/// Events observed during one scoped capture.
#[derive(Default)]
pub(crate) struct Captured {
    /// Events in emission order.
    events: Mutex<Vec<CapturedEvent>>,
}

impl Captured {
    /// Return a copy of the events seen so far.
    #[must_use]
    pub(crate) fn events(&self) -> Vec<CapturedEvent> {
        lock(&self.events).clone()
    }
}

/// Lock a capture field, recovering from a poisoned mutex.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Records every event's level and complete field map.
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

/// Keep one registered dispatcher alive for the lifetime of the test binary.
fn pin_global_max_level() {
    static PINNED: OnceLock<tracing::Dispatch> = OnceLock::new();
    let _ = PINNED.get_or_init(|| tracing::Dispatch::new(Registry::default()));
}

/// Run `action` under a capture layer installed on this thread only.
pub(crate) fn capture_during<R>(action: impl FnOnce() -> R) -> (R, Arc<Captured>) {
    pin_global_max_level();
    let captured = Arc::new(Captured::default());
    let subscriber = Registry::default().with(CaptureLayer(Arc::clone(&captured)));
    let result = tracing::subscriber::with_default(subscriber, action);
    (result, captured)
}

/// Assert that no captured event field echoes the sensitive text.
pub(crate) fn assert_no_input_leaked(captured: &Captured, sensitive: &str) {
    let rendered = format!("{:?}", captured.events());
    assert!(
        !rendered.contains(sensitive),
        "no event may record the sensitive text {sensitive:?}; captured: {rendered}"
    );
}
