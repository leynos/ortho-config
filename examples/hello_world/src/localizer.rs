//! Demo localiser showcasing how applications can layer Fluent resources over
//! the embedded defaults provided by `ortho_config`.
//!
//! The example embeds English and Japanese catalogues and builds a
//! [`FluentLocalizer`] so the CLI copy is translated through the same abstraction
//! used by consumer binaries. Should localisation setup fail, the localiser
//! falls back to [`NoOpLocalizer`] and retains the stock `clap` strings.
//!
//! Locale selection reads the POSIX environment variables (`LC_ALL`, then
//! `LC_MESSAGES`, then `LANG`) through [`EnvLocaleResolver`], falling back to
//! `en-US` when none names a locale.

use ortho_config::{
    EnvLocaleResolver, FluentLocalizer, FluentLocalizerBuilder, FluentLocalizerError,
    LanguageIdentifier, LocaleResolver, LocalizationArgs, Localizer, NoOpLocalizer,
    OrthoConfigLocalization, langid,
};
use tracing::warn;

use crate::cli::CommandLine;

/// Base identifier for the hello world CLI catalogue (derive-derived).
pub const CLI_BASE_MESSAGE_ID: &str = CommandLine::LOCALIZATION_BASE;
/// Identifier used for the short CLI description (derive-derived).
pub const CLI_ABOUT_MESSAGE_ID: &str = CommandLine::ABOUT_ID;
/// Identifier used for the long CLI description (derive-derived).
pub const CLI_LONG_ABOUT_MESSAGE_ID: &str = CommandLine::LONG_ABOUT_ID;
/// Identifier for the usage string presented on `--help` (derive-derived).
pub const CLI_USAGE_MESSAGE_ID: &str = CommandLine::USAGE_ID;

/// Embedded default English catalogue, also used for unsupported locales.
const HELLO_WORLD_EN_US: &str = include_str!("../locales/en-US/messages.ftl");
/// Embedded Japanese catalogue selected for Japanese language identifiers.
const HELLO_WORLD_JA: &str = include_str!("../locales/ja/messages.ftl");

/// Localiser that layers the example's Fluent catalogue over the embedded defaults.
pub struct DemoLocalizer {
    /// Configured translator when Fluent setup succeeded; absent on fallback.
    inner: Option<FluentLocalizer>,
    /// Always available fallback that preserves stock Clap messages.
    noop: NoOpLocalizer,
}

impl Default for DemoLocalizer {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoLocalizer {
    /// Builds the demo localiser using the detected system locale,
    /// falling back to [`NoOpLocalizer`] if Fluent setup fails.
    ///
    /// # Examples
    /// ```rust
    /// use clap::CommandFactory;
    /// use hello_world::cli::{CommandLine, LocalizeCmd};
    /// use hello_world::localizer::DemoLocalizer;
    /// use ortho_config::OrthoConfigLocalization;
    ///
    /// let localizer = DemoLocalizer::new();
    /// let command = CommandLine::command()
    ///     .with_base(CommandLine::LOCALIZATION_BASE)
    ///     .localize(&localizer);
    /// assert!(command.get_about().is_some());
    /// ```
    ///
    #[must_use]
    pub fn new() -> Self {
        Self::for_locale(detect_locale())
    }

    /// Builds the demo localiser for a specific locale,
    /// falling back to [`NoOpLocalizer`] if Fluent setup fails.
    #[must_use]
    pub fn for_locale(locale: LanguageIdentifier) -> Self {
        match Self::try_for_locale(locale) {
            Ok(localiser) => localiser,
            Err(error) => {
                warn!(?error, "falling back to no-op localiser");
                Self {
                    inner: None,
                    noop: NoOpLocalizer::new(),
                }
            }
        }
    }

    /// Attempts to construct the demo localiser for a specific locale.
    ///
    /// # Errors
    ///
    /// Returns an error when the embedded Fluent catalogue cannot be parsed
    /// or registered for the requested locale.
    pub fn try_for_locale(locale: LanguageIdentifier) -> Result<Self, FluentLocalizerError> {
        let resources = consumer_resources_for(&locale);
        Ok(Self {
            inner: Some(
                FluentLocalizerBuilder::new(locale)
                    .with_consumer_resources(resources)
                    .try_build()?,
            ),
            noop: NoOpLocalizer::new(),
        })
    }

    /// Attempts to construct the demo localiser for English (en-US).
    ///
    /// # Errors
    ///
    /// Returns an error when the embedded Fluent catalogue cannot be parsed
    /// or registered.
    pub fn try_new() -> Result<Self, FluentLocalizerError> {
        Self::try_for_locale(langid!("en-US"))
    }

    /// Returns the underlying [`FluentLocalizer`] when available so consumers
    /// can reuse the same catalogue instance.
    #[must_use]
    pub const fn fluent(&self) -> Option<&FluentLocalizer> {
        self.inner.as_ref()
    }

    /// Provides a no-op localiser for callers that do not ship translations yet.
    #[must_use]
    pub const fn noop() -> NoOpLocalizer {
        NoOpLocalizer::new()
    }
}

impl Localizer for DemoLocalizer {
    fn lookup(&self, id: &str, args: Option<&LocalizationArgs<'_>>) -> Option<String> {
        self.inner.as_ref().map_or_else(
            || self.noop.lookup(id, args),
            |fluent| fluent.lookup(id, args),
        )
    }
}

impl std::fmt::Debug for DemoLocalizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = if self.inner.is_some() {
            "fluent"
        } else {
            "noop"
        };

        f.debug_struct("DemoLocalizer")
            .field("inner", &inner)
            .field("noop", &self.noop)
            .finish()
    }
}

/// Returns the consumer resources appropriate for the given locale.
fn consumer_resources_for(locale: &LanguageIdentifier) -> Vec<&'static str> {
    if is_japanese(locale) {
        vec![HELLO_WORLD_JA]
    } else {
        vec![HELLO_WORLD_EN_US]
    }
}

/// Checks whether the locale represents a Japanese variant.
fn is_japanese(locale: &LanguageIdentifier) -> bool {
    locale.language.as_str() == "ja"
}

/// Detects the preferred boot locale from the process environment.
///
/// Delegates to [`EnvLocaleResolver`], so the example and an application use
/// one POSIX interpreter: `LC_ALL`, then `LC_MESSAGES`, then `LANG`, with
/// codesets and modifiers discarded and `C` and `POSIX` meaning English.
#[must_use]
pub fn detect_locale() -> LanguageIdentifier {
    EnvLocaleResolver::from_process_env().boot_locale()
}

#[cfg(test)]
mod tests {
    //! Unit tests for the demo localizer.

    use super::*;
    use rstest::rstest;
    use std::collections::HashMap;

    #[test]
    fn demo_localiser_returns_copy() {
        let localiser = DemoLocalizer::try_new().expect("demo localiser should build");
        let about = localiser
            .lookup(CLI_ABOUT_MESSAGE_ID, None)
            .expect("demo copy should exist");
        assert!(about.contains("greeting"));
    }

    #[test]
    fn demo_localiser_formats_long_description() {
        let localiser = DemoLocalizer::try_new().expect("demo localiser should build");
        let mut args: LocalizationArgs<'_> = HashMap::new();
        args.insert("binary", "hello-world".into());
        let long_about = localiser
            .lookup(CLI_LONG_ABOUT_MESSAGE_ID, Some(&args))
            .expect("long description should exist");
        assert!(long_about.contains("hello-world"));
    }

    #[test]
    fn fluent_returns_inner_reference() {
        let localiser = DemoLocalizer::try_new().expect("demo localiser should build");
        let inner_ptr = localiser
            .inner
            .as_ref()
            .map(std::ptr::from_ref::<FluentLocalizer>)
            .expect("expected fluent inner");

        let exposed = localiser.fluent().expect("fluent inner should be exposed");
        assert!(std::ptr::eq(inner_ptr, exposed));
    }

    #[test]
    fn fluent_is_none_when_noop() {
        let localiser = DemoLocalizer {
            inner: None,
            noop: NoOpLocalizer::new(),
        };

        assert!(localiser.fluent().is_none());
    }

    /// Asserts that the localiser for the given locale translates clap error
    /// messages containing the expected substring.
    fn assert_clap_error_translation(locale: LanguageIdentifier, expected_substring: &str) {
        let locale_str = locale.to_string();
        let localiser = match DemoLocalizer::try_for_locale(locale) {
            Ok(localiser) => localiser,
            Err(e) => panic!("localiser for {locale_str} should build: {e}"),
        };

        let mut args: LocalizationArgs<'_> = HashMap::new();
        args.insert("subcommand", "unknown-workflow".into());

        let Some(message) = localiser.lookup("clap-error-invalid-subcommand", Some(&args)) else {
            panic!("catalogue for {locale_str} should include clap error copy");
        };

        assert!(
            message.contains(expected_substring),
            "expected '{expected_substring}' in clap error for {locale_str}, got: {message}"
        );
    }

    /// Confirms each bundled catalogue translates the clap error copy.
    #[rstest]
    #[case::english(langid!("en-US"), "Pick one of the available workflows")]
    #[case::japanese(langid!("ja"), "利用可能なワークフロー")]
    fn localiser_translates_clap_errors(
        #[case] locale: LanguageIdentifier,
        #[case] expected_substring: &str,
    ) {
        assert_clap_error_translation(locale, expected_substring);
    }

    #[test]
    fn japanese_localiser_returns_japanese_copy() {
        let localiser =
            DemoLocalizer::try_for_locale(langid!("ja")).expect("Japanese localiser should build");
        let about = localiser
            .lookup(CLI_ABOUT_MESSAGE_ID, None)
            .expect("Japanese demo copy should exist");
        assert!(about.contains("挨拶"));
    }
}
