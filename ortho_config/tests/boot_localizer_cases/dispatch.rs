//! Finalization dispatch through the stored or a replacement resolver.
//!
//! These cases verify that `finalize` asks the stored resolver once,
//! `finalize_with` asks only the replacement, resolver-internal fallback may
//! consult replacement policy, composed localizers keep their factory-supplied
//! effective locale, and the environment resolver uses only injected state.

use super::support::{
    RecordingResolverHandle, ResolverCall, ScopedCapture, ScriptedFactory, TestLocalizer,
    deterministic_translator, event_pairs, expected_event, recording_resolver, scoped_capture,
    scripted_factory,
};
use ortho_config::{
    BootLocalizer, ConfigLocaleResolver, EnvLocaleResolver, LanguageIdentifier, LocaleResolver,
    Localizer, LocalizerSelection, MapEnv, TerminalReason, langid,
};
use pretty_assertions::assert_eq;
use rstest::rstest;
use std::convert::Infallible;
use std::sync::Arc;
use tracing::Level;

/// A factory may return an already composed localizer and report an effective
/// locale that differs from the requested preference.
#[rstest]
fn composed_localizer_keeps_its_effective_locale_independent_of_request(
    deterministic_translator: TestLocalizer,
    recording_resolver: RecordingResolverHandle,
) {
    let shared: Arc<dyn Localizer> = Arc::new(deterministic_translator);
    let factory = move |_requested: &LanguageIdentifier| -> Result<LocalizerSelection, Infallible> {
        Ok(LocalizerSelection::new(Arc::clone(&shared), langid!("fr")))
    };
    let handle = BootLocalizer::new(recording_resolver.shared(), factory).build();

    assert_eq!(
        handle.snapshot().requested_locale(),
        &langid!("en-GB"),
        "the requested preference must remain the boot locale"
    );
    assert_eq!(
        handle.snapshot().effective_locale(),
        Some(&langid!("fr")),
        "the selection's effective locale must not be inferred from the request"
    );
    assert_eq!(
        handle
            .snapshot()
            .localizer()
            .lookup("probe", None)
            .as_deref(),
        Some("direct:probe"),
        "the composed translator must be used unchanged"
    );
    handle.complete_terminal(TerminalReason::Other);
}

/// `finalize_with` uses the replacement resolver's merged moment and never
/// asks the stored resolver for its merged answer.
#[rstest]
fn finalize_with_asks_the_replacement_resolver_once(
    recording_resolver: RecordingResolverHandle,
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
) {
    scripted_factory.succeed("boot", langid!("fr"));
    scripted_factory.succeed("final", langid!("de"));
    let replacement = RecordingResolverHandle::new(langid!("nl-NL"), langid!("es-ES"));
    let (result, captured) = scoped_capture.during(|| {
        BootLocalizer::new(recording_resolver.shared(), scripted_factory.factory())
            .build()
            .finalize_with(replacement.shared(), Some("ja-JP"))
    });

    assert_eq!(
        recording_resolver.calls(),
        vec![ResolverCall::Boot],
        "the stored resolver must not be asked for its merged moment"
    );
    assert_eq!(
        replacement.calls(),
        vec![ResolverCall::Merged(Some("ja-JP".to_owned()))],
        "the replacement resolver's merged moment must be asked once"
    );
    assert_eq!(
        result.requested_locale(),
        &langid!("es-ES"),
        "the final request must come from the replacement resolver"
    );
    assert_eq!(
        result.effective_locale(),
        Some(&langid!("de")),
        "the effective locale must come from the final build"
    );
    assert_eq!(
        scripted_factory.requests(),
        vec![langid!("en-GB"), langid!("es-ES")],
        "the factory must see the boot and replacement requests"
    );
    assert_eq!(
        event_pairs(&captured),
        Vec::new(),
        "finalize_with must not warn"
    );
}

/// A config-aware replacement resolver may consult its primary resolver's
/// merged policy internally.
#[rstest]
fn finalize_with_allows_resolver_internal_fallback(
    recording_resolver: RecordingResolverHandle,
    scripted_factory: ScriptedFactory,
) {
    scripted_factory.succeed("boot", langid!("fr"));
    scripted_factory.succeed("final", langid!("de"));
    let primary = RecordingResolverHandle::new(langid!("en-GB"), langid!("it-IT"));
    let replacement: Arc<dyn LocaleResolver> =
        Arc::new(ConfigLocaleResolver::new(primary.shared(), None));
    let result = BootLocalizer::new(recording_resolver.shared(), scripted_factory.factory())
        .build()
        .finalize_with(replacement, None);

    assert_eq!(
        primary.calls(),
        vec![ResolverCall::Merged(None)],
        "the replacement's internal fallback must reach its primary merged moment"
    );
    assert_eq!(
        result.requested_locale(),
        &langid!("it-IT"),
        "the fallback locale must become the final request"
    );
    assert_eq!(
        scripted_factory.requests(),
        vec![langid!("en-GB"), langid!("it-IT")],
        "the factory must receive the replacement's resolved request"
    );
}

/// The environment resolver reads only the injected `MapEnv`, not the
/// process environment, and records its boot decision under the collector.
#[rstest]
fn env_resolver_through_injected_map_env_is_deterministic(
    scripted_factory: ScriptedFactory,
    scoped_capture: ScopedCapture,
) {
    let env = Arc::new(MapEnv::new().with_var("LANG", "fr_CA.UTF-8"));
    let resolver: Arc<dyn LocaleResolver> = Arc::new(EnvLocaleResolver::new(env));
    scripted_factory.succeed("env", langid!("fr"));
    scripted_factory.succeed("final", langid!("de"));
    let (result, captured) = scoped_capture.during(|| {
        BootLocalizer::new(resolver, scripted_factory.factory())
            .build()
            .finalize(Some("de-DE"))
    });

    assert_eq!(
        result.requested_locale(),
        &langid!("de-DE"),
        "the explicit override must win over the environment fallback"
    );
    assert_eq!(
        scripted_factory.requests(),
        vec![langid!("fr-CA"), langid!("de-DE")],
        "the boot locale must come from the injected environment"
    );
    assert_eq!(
        event_pairs(&captured),
        vec![expected_event(
            Level::DEBUG,
            &[
                ("event", "locale.boot_resolved"),
                ("message", "boot locale resolved"),
                ("variable", "LANG"),
                ("form", "tag"),
            ],
        )],
        "the environment resolver must record exactly its boot decision"
    );
}
