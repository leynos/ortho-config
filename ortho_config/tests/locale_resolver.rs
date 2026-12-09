//! Integration coverage for the shipped locale resolvers.
//!
//! Every case drives the public API through the crate root, so a resolver that
//! stops honouring an override, drops the configured value, or answers the boot
//! moment from the wrong source fails here rather than in a downstream
//! application.

#[path = "locale_resolver_cases/capture.rs"]
mod capture;
#[path = "locale_resolver_cases/precedence.rs"]
mod precedence;
#[path = "locale_resolver_cases/telemetry.rs"]
mod telemetry;

use capture::allow_events;
use ortho_config::{
    ConfigLocaleResolver, EnvLocaleResolver, FixedLocaleResolver, LanguageIdentifier,
    LocaleResolver, langid,
};
use pretty_assertions::assert_eq;
use rstest::rstest;
use std::ffi::OsString;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A non-Unicode environment value for the skip-path cases.
///
/// Unix and Windows expose a documented way to build a native string that is
/// not valid Unicode. Elsewhere an empty value takes the same skip path, so
/// the precedence oracle still holds, though only the platform-gated tests
/// assert the `non_unicode` reason.
#[cfg(unix)]
fn non_unicode_value() -> OsString {
    use std::os::unix::ffi::OsStringExt as _;

    // A valid POSIX prefix with an invalid trailing byte, so a lossy decode
    // would turn it into a usable locale and hide the bug.
    OsString::from_vec(vec![b'j', b'a', b'_', b'J', b'P', b'.', 0xFF])
}

/// Build the Windows non-Unicode value: a usable prefix and an unpaired
/// surrogate.
///
/// The surrogate follows the `.`, so a lossy decode would leave `ja_JP` and
/// turn the value usable, which the precedence oracle would catch.
#[cfg(windows)]
fn non_unicode_value() -> OsString {
    use std::os::windows::ffi::OsStringExt as _;

    OsString::from_wide(&[
        u16::from(b'j'),
        u16::from(b'a'),
        u16::from(b'_'),
        u16::from(b'J'),
        u16::from(b'P'),
        u16::from(b'.'),
        0xD800,
    ])
}

/// Fall back to an empty value where no non-Unicode string can be built.
#[cfg(not(any(unix, windows)))]
fn non_unicode_value() -> OsString {
    OsString::new()
}

/// One recorded call into a test resolver.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Call {
    /// The boot moment was asked.
    Boot,
    /// The merged moment was asked with this explicit override.
    Merged(Option<String>),
}

/// A resolver whose boot and merged answers differ, recording every call.
///
/// The distinct answers make it impossible for a test to pass when the
/// configured resolver asks the wrong moment: `en-GB` can only come from
/// `boot_locale` and `es-ES` only from `merged_locale(None)`.
struct RecordingResolver {
    /// Answer for the boot moment.
    boot: LanguageIdentifier,
    /// Answer for the merged moment when no override is supplied.
    merged: LanguageIdentifier,
    /// Calls observed so far, in order.
    calls: Mutex<Vec<Call>>,
}

impl RecordingResolver {
    /// Build a resolver answering `boot` before the merge and `merged` after.
    const fn new(boot: LanguageIdentifier, merged: LanguageIdentifier) -> Self {
        Self {
            boot,
            merged,
            calls: Mutex::new(Vec::new()),
        }
    }

    /// Return a copy of the calls observed so far.
    fn calls(&self) -> Vec<Call> {
        self.lock().clone()
    }

    /// Lock the call log, recovering from a poisoned mutex.
    fn lock(&self) -> MutexGuard<'_, Vec<Call>> {
        self.calls.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl LocaleResolver for RecordingResolver {
    fn boot_locale(&self) -> LanguageIdentifier {
        self.lock().push(Call::Boot);
        self.boot.clone()
    }

    fn merged_locale(&self, explicit: Option<&str>) -> LanguageIdentifier {
        self.lock().push(Call::Merged(explicit.map(str::to_owned)));
        self.merged.clone()
    }
}

/// The shared primary resolver: `en-GB` before the merge, `es-ES` after.
fn recording_primary() -> Arc<RecordingResolver> {
    Arc::new(RecordingResolver::new(langid!("en-GB"), langid!("es-ES")))
}

/// A custom resolver that fixes the boot locale and keeps the provided rules.
struct AlwaysJapanese;

impl LocaleResolver for AlwaysJapanese {
    fn boot_locale(&self) -> LanguageIdentifier {
        langid!("ja")
    }
}

/// Check the provided `merged_locale` rules on a resolver that only overrides
/// `boot_locale`.
///
/// A custom implementation that forgets to override the merged moment must
/// still honour a valid override, ignore a blank one, and ignore an unparsable
/// one. This is the behaviour the trait documentation promises implementors.
#[rstest]
#[case::absent(None, langid!("ja"))]
#[case::blank(Some("   "), langid!("ja"))]
#[case::unparsable(Some("not_a_locale!"), langid!("ja"))]
#[case::valid(Some("fr-CA"), langid!("fr-CA"))]
fn a_custom_resolver_keeps_the_provided_merge_rules(
    #[case] explicit: Option<&str>,
    #[case] expected: LanguageIdentifier,
) {
    let merged = allow_events(|| AlwaysJapanese.merged_locale(explicit));
    assert_eq!(
        merged, expected,
        "the provided merged_locale must apply its documented override rules"
    );
}

/// A fixed resolver honours a valid override and nothing else.
///
/// The malformed cases prove the crate rejects text that `unic-langid` alone
/// would accept: `en-1.ab` has a variant the parser admits, and the escape
/// sequence is punctuation the parser tolerates. POSIX suffixes are not
/// override syntax, so `ja_JP.UTF-8` is rejected rather than interpreted.
#[rstest]
#[case::absent(None, langid!("en-GB"))]
#[case::blank(Some("   "), langid!("en-GB"))]
#[case::unparsable(Some("not_a_locale!"), langid!("en-GB"))]
#[case::malformed_variant(Some("en-1.ab"), langid!("en-GB"))]
#[case::escape_sequence(Some("en-\u{1b}[31m"), langid!("en-GB"))]
#[case::posix_suffix_is_not_override_syntax(Some("ja_JP.UTF-8"), langid!("en-GB"))]
#[case::valid(Some("fr-CA"), langid!("fr-CA"))]
#[case::surrounding_whitespace(Some("  ja-JP  "), langid!("ja-JP"))]
fn a_fixed_resolver_honours_only_a_valid_override(
    #[case] explicit: Option<&str>,
    #[case] expected: LanguageIdentifier,
) {
    let resolver = FixedLocaleResolver::new(langid!("en-GB"));
    let merged = allow_events(|| resolver.merged_locale(explicit));
    assert_eq!(
        merged, expected,
        "a fixed boot locale must not change the override rules"
    );
}

/// The configured resolver applies explicit, then configured, then primary.
///
/// Each case also pins the primary's call log, which distinguishes "the
/// configured value answered" from "the primary happened to answer the same
/// tag": an unnecessary delegation would show up as a `Merged` call.
#[rstest]
#[case::no_override_configured(None, Some(langid!("ja")), langid!("ja"), vec![])]
#[case::blank_override_configured(Some("  "), Some(langid!("ja")), langid!("ja"), vec![])]
#[case::unparsable_override_configured(
    Some("not_a_locale!"),
    Some(langid!("ja")),
    langid!("ja"),
    vec![]
)]
#[case::valid_override_configured(Some("fr-CA"), Some(langid!("ja")), langid!("fr-CA"), vec![])]
#[case::no_override_unconfigured(
    None,
    None,
    langid!("es-ES"),
    vec![Call::Merged(None)]
)]
#[case::blank_override_unconfigured(
    Some("   "),
    None,
    langid!("es-ES"),
    vec![Call::Merged(None)]
)]
#[case::unparsable_override_unconfigured(
    Some("not_a_locale!"),
    None,
    langid!("es-ES"),
    vec![Call::Merged(None)]
)]
#[case::valid_override_unconfigured(Some("fr-CA"), None, langid!("fr-CA"), vec![])]
fn a_configured_resolver_prefers_explicit_then_configured_then_primary(
    #[case] explicit: Option<&str>,
    #[case] configured: Option<LanguageIdentifier>,
    #[case] expected: LanguageIdentifier,
    #[case] expected_calls: Vec<Call>,
) {
    let primary = recording_primary();
    let resolver = ConfigLocaleResolver::new(primary.clone(), configured);

    let merged = allow_events(|| resolver.merged_locale(explicit));
    assert_eq!(
        merged, expected,
        "the merged locale must follow explicit, configured, primary"
    );
    assert_eq!(
        primary.calls(),
        expected_calls,
        "the primary must be consulted only when it decides the answer"
    );
}

/// The configured resolver boots from its primary whatever is configured.
///
/// Configuration has not merged when the boot locale is needed, so a
/// configured value must not leak into the boot answer.
#[rstest]
#[case::configured(Some(langid!("ja")))]
#[case::unconfigured(None)]
fn a_configured_resolver_boots_from_its_primary(#[case] configured: Option<LanguageIdentifier>) {
    let primary = recording_primary();
    let resolver = ConfigLocaleResolver::new(primary.clone(), configured);

    let boot = allow_events(|| resolver.boot_locale());
    assert_eq!(
        boot,
        langid!("en-GB"),
        "the boot locale must come from the primary, not from configuration"
    );
    assert_eq!(
        primary.calls(),
        vec![Call::Boot],
        "boot must ask the primary exactly once and never the merged moment"
    );
}

/// Both shipped resolvers can be held as trait objects.
///
/// The trait must stay object-safe because the next roadmap item holds it as
/// `Arc<dyn LocaleResolver>`.
#[test]
fn shipped_resolvers_can_be_held_as_trait_objects() {
    let fixed: Arc<dyn LocaleResolver> = Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
    let configured = ConfigLocaleResolver::new(fixed, Some(langid!("ja")));
    let shared: Arc<dyn LocaleResolver> = Arc::new(configured);

    let (boot, merged) = allow_events(|| (shared.boot_locale(), shared.merged_locale(None)));
    assert_eq!(
        boot,
        langid!("en-GB"),
        "the trait object must keep answering the boot moment"
    );
    assert_eq!(
        merged,
        langid!("ja"),
        "the trait object must keep applying the configured locale"
    );
}

/// Every resolver is reachable through the crate root and the public module.
///
/// Both paths must name one type, in both directions, and the module-path
/// trait object must be the same trait the root exposes. Dropping a name from
/// either re-export list makes this fail to compile.
#[test]
fn resolvers_are_exported_through_both_public_paths() {
    use ortho_config::localizer::{
        ConfigLocaleResolver as ConfigViaModule, EnvLocaleResolver as EnvViaModule,
        FixedLocaleResolver as FixedViaModule, LocaleResolver as ResolverViaModule,
    };

    // Build through one path, use where the other path is expected.
    let fixed: FixedLocaleResolver = FixedViaModule::new(langid!("en-GB"));
    let fixed_via_module: FixedViaModule = fixed.clone();
    let primary: Arc<dyn ResolverViaModule> = Arc::new(fixed_via_module);
    let configured: ConfigLocaleResolver = ConfigViaModule::new(primary, Some(langid!("ja")));
    let environment: EnvViaModule = EnvLocaleResolver::from_process_env();
    let environment_via_root: EnvLocaleResolver = environment;

    let boot = allow_events(|| configured.boot_locale());
    assert_eq!(
        boot,
        langid!("en-GB"),
        "a configured resolver built through the module path must boot normally"
    );
    let merged = allow_events(|| environment_via_root.merged_locale(Some("fr-CA")));
    assert_eq!(
        merged,
        langid!("fr-CA"),
        "an environment resolver from the module path must share the root rules"
    );
}
