//! Shared fixtures for the boot-localizer lifecycle tests.
//!
//! The fixtures keep every observation deterministic: the recording resolver
//! logs both locale moments, the scripted factory hands out labelled
//! translators or non-cloneable errors, and the capture wrapper supplies the
//! same scoped tracing collector to every test.

use crate::capture::{Captured, capture_during};
use ortho_config::{
    LanguageIdentifier, LocaleResolver, LocalizationArgs, Localizer, LocalizerSelection, langid,
};
use rstest::fixture;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tracing::Level;

/// Event key emitted for a rejected locale override.
pub(crate) const OVERRIDE_REJECTED_EVENT: &str = "locale.override_rejected";

/// Message emitted for a rejected locale override.
pub(crate) const OVERRIDE_REJECTED_MESSAGE: &str = "unparsable locale override ignored";

/// Event key emitted when a live boot handle is dropped pending completion.
pub(crate) const BOOT_ABANDONED_EVENT: &str = "locale.boot_abandoned";

/// Message emitted when a live boot handle is dropped pending completion.
pub(crate) const BOOT_ABANDONED_MESSAGE: &str = "boot localizer handle dropped without completion";

/// Error code returned when the scripted factory has no step left.
pub(crate) const UNEXPECTED_BUILD_CODE: u32 = 9001;

/// Lock a fixture mutex, recovering from a poisoned guard.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One recorded call into the recording resolver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ResolverCall {
    /// The boot moment was asked.
    Boot,
    /// The merged moment was asked with this explicit override.
    Merged(Option<String>),
}

/// A resolver recording both locale moments and returning fixed answers.
pub(crate) struct RecordingResolver {
    /// Answer returned by the boot moment.
    boot: LanguageIdentifier,
    /// Answer returned by the merged moment, ignoring any override.
    merged: LanguageIdentifier,
    /// Recorded calls in order.
    calls: Mutex<Vec<ResolverCall>>,
}

impl RecordingResolver {
    /// Create a resolver with distinct boot and merged answers.
    const fn new(boot: LanguageIdentifier, merged: LanguageIdentifier) -> Self {
        Self {
            boot,
            merged,
            calls: Mutex::new(Vec::new()),
        }
    }

    /// Record one call for later ordered-trace assertions.
    fn record(&self, call: ResolverCall) {
        lock(&self.calls).push(call);
    }

    /// Return a copy of the recorded calls.
    fn calls(&self) -> Vec<ResolverCall> {
        lock(&self.calls).clone()
    }
}

impl LocaleResolver for RecordingResolver {
    /// Record the boot call and answer with the scripted boot locale.
    fn boot_locale(&self) -> LanguageIdentifier {
        self.record(ResolverCall::Boot);
        self.boot.clone()
    }

    /// Record the merged call and answer with the scripted merged locale.
    fn merged_locale(&self, explicit: Option<&str>) -> LanguageIdentifier {
        self.record(ResolverCall::Merged(explicit.map(str::to_owned)));
        self.merged.clone()
    }
}

/// Shared handle to a recording resolver and its call log.
#[derive(Clone)]
pub(crate) struct RecordingResolverHandle {
    /// The shared resolver under test.
    resolver: Arc<RecordingResolver>,
}

impl RecordingResolverHandle {
    /// Create a recording resolver with explicit boot and merged answers.
    #[must_use]
    pub(crate) fn new(boot: LanguageIdentifier, merged: LanguageIdentifier) -> Self {
        Self {
            resolver: Arc::new(RecordingResolver::new(boot, merged)),
        }
    }

    /// Clone the resolver as the trait object the builder accepts.
    #[must_use]
    pub(crate) fn shared(&self) -> Arc<dyn LocaleResolver> {
        self.resolver.clone()
    }

    /// Return a copy of the calls recorded so far.
    #[must_use]
    pub(crate) fn calls(&self) -> Vec<ResolverCall> {
        self.resolver.calls()
    }
}

/// Fixture providing a recording resolver whose two answers differ.
#[fixture]
pub(crate) fn recording_resolver() -> RecordingResolverHandle {
    RecordingResolverHandle::new(langid!("en-GB"), langid!("fr-FR"))
}

/// An error that deliberately does not implement `Clone`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct UniqueError {
    /// Distinguishing code used for identity assertions.
    pub(crate) code: u32,
}

impl UniqueError {
    /// Create an error with a unique code.
    #[must_use]
    pub(crate) const fn new(code: u32) -> Self {
        Self { code }
    }
}

/// Fixture providing one unique non-cloneable error.
#[fixture]
pub(crate) fn unique_error() -> UniqueError {
    UniqueError::new(41)
}

/// One scripted outcome for a factory invocation.
enum FactoryStep {
    /// Build a deterministic translator with a label and effective locale.
    Succeed {
        /// Label returned in every lookup result.
        label: &'static str,
        /// Effective catalogue locale reported by the selection.
        effective: LanguageIdentifier,
    },
    /// Fail with one unique error.
    Fail(UniqueError),
    /// Panic from inside the callback.
    Panic,
}

/// Shared state behind a scripted factory closure.
struct FactoryState {
    /// Scripted steps in invocation order.
    steps: Mutex<VecDeque<FactoryStep>>,
    /// Requested preferences in invocation order.
    requests: Mutex<Vec<LanguageIdentifier>>,
}

impl FactoryState {
    /// Consume one scripted step and record the requested preference.
    fn invoke(&self, requested: &LanguageIdentifier) -> Result<LocalizerSelection, UniqueError> {
        lock(&self.requests).push(requested.clone());
        let step = lock(&self.steps).pop_front();
        match step {
            Some(FactoryStep::Succeed { label, effective }) => {
                let localizer: Arc<dyn Localizer> = Arc::new(TestLocalizer {
                    label,
                    locale: effective.clone(),
                });
                Ok(LocalizerSelection::new(localizer, effective))
            }
            Some(FactoryStep::Fail(error)) => Err(error),
            Some(FactoryStep::Panic) => panic_callback(),
            None => Err(UniqueError::new(UNEXPECTED_BUILD_CODE)),
        }
    }
}

/// Deliberately unwind from inside a scripted callback.
fn panic_callback() -> ! {
    panic!("scripted factory callback panicked");
}

/// A deterministic translator that prefixes each lookup with its label.
#[derive(Debug, Clone)]
pub(crate) struct TestLocalizer {
    /// Prefix returned with every requested message identifier.
    label: &'static str,
    /// Effective locale reported by this translator.
    locale: LanguageIdentifier,
}

impl TestLocalizer {
    /// Create a translator with a lookup label and effective locale.
    #[must_use]
    pub(crate) const fn new(label: &'static str, locale: LanguageIdentifier) -> Self {
        Self { label, locale }
    }
}

impl Localizer for TestLocalizer {
    /// Return the label and identifier so tests can identify this translator.
    fn lookup(&self, id: &str, _args: Option<&LocalizationArgs<'_>>) -> Option<String> {
        Some(format!("{}:{id}", self.label))
    }

    /// Report the fixed locale this translator represents.
    fn locale(&self) -> Option<&LanguageIdentifier> {
        Some(&self.locale)
    }
}

/// Fixture providing one deterministic translator.
#[fixture]
pub(crate) fn deterministic_translator() -> TestLocalizer {
    TestLocalizer::new("direct", langid!("fr"))
}

/// A scripted factory handing out deterministic translators or errors.
pub(crate) struct ScriptedFactory {
    /// Shared state observed by the callable and the test.
    state: Arc<FactoryState>,
}

impl ScriptedFactory {
    /// Create a factory with an empty script.
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            state: Arc::new(FactoryState {
                steps: Mutex::new(VecDeque::new()),
                requests: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Append a successful translation build.
    pub(crate) fn succeed(&self, label: &'static str, effective: LanguageIdentifier) {
        lock(&self.state.steps).push_back(FactoryStep::Succeed { label, effective });
    }

    /// Append a failing build with the given error code.
    pub(crate) fn fail(&self, code: u32) {
        lock(&self.state.steps).push_back(FactoryStep::Fail(UniqueError::new(code)));
    }

    /// Append a failing build carrying a supplied non-cloneable error.
    pub(crate) fn fail_with(&self, error: UniqueError) {
        lock(&self.state.steps).push_back(FactoryStep::Fail(error));
    }

    /// Append a callback that unwinds.
    pub(crate) fn panics(&self) {
        lock(&self.state.steps).push_back(FactoryStep::Panic);
    }

    /// Return the requested preferences recorded so far.
    #[must_use]
    pub(crate) fn requests(&self) -> Vec<LanguageIdentifier> {
        lock(&self.state.requests).clone()
    }

    /// Build a callable closure sharing this factory's script.
    pub(crate) fn factory(
        &self,
    ) -> impl Fn(&LanguageIdentifier) -> Result<LocalizerSelection, UniqueError> + 'static {
        let state = Arc::clone(&self.state);
        move |requested| state.invoke(requested)
    }
}

/// Fixture providing a fresh scripted factory.
#[fixture]
pub(crate) fn scripted_factory() -> ScriptedFactory {
    ScriptedFactory::new()
}

/// Fixture wrapper around the scoped tracing collector.
///
/// The wrapper carries no state; it exists so each test takes the collector
/// as a fixture value and calls the capture helper as a method.
pub(crate) struct ScopedCapture;

impl ScopedCapture {
    /// Run `action` while recording events on this thread only.
    pub(crate) fn during<R>(&self, action: impl FnOnce() -> R) -> (R, Arc<Captured>) {
        // Borrowing the fixture token attaches the capture helper to it.
        let _ = self;
        capture_during(action)
    }
}

/// Fixture providing the scoped tracing collector.
#[fixture]
pub(crate) fn scoped_capture() -> ScopedCapture {
    ScopedCapture
}

/// Convert a capture into level-plus-field pairs for whole-trace comparison.
#[must_use]
pub(crate) fn event_pairs(captured: &Captured) -> Vec<(Level, BTreeMap<String, String>)> {
    captured
        .events()
        .iter()
        .map(|event| (event.level(), event.fields().clone()))
        .collect()
}

/// Build one expected level-and-fields pair from literal entries.
#[must_use]
pub(crate) fn expected_event(
    level: Level,
    entries: &[(&str, &str)],
) -> (Level, BTreeMap<String, String>) {
    let fields = entries
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    (level, fields)
}

/// The complete expected abandoned-handle warning pair.
#[must_use]
pub(crate) fn abandoned_event() -> (Level, BTreeMap<String, String>) {
    expected_event(
        Level::WARN,
        &[
            ("event", BOOT_ABANDONED_EVENT),
            ("message", BOOT_ABANDONED_MESSAGE),
        ],
    )
}

/// The complete expected rejected-override warning pair.
#[must_use]
pub(crate) fn override_rejected_event() -> (Level, BTreeMap<String, String>) {
    expected_event(
        Level::WARN,
        &[
            ("event", OVERRIDE_REJECTED_EVENT),
            ("message", OVERRIDE_REJECTED_MESSAGE),
        ],
    )
}
