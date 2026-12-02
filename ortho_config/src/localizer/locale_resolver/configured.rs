//! A locale resolver that applies a locale read from merged configuration.

use super::{LocaleResolver, explicit_locale};
use crate::LanguageIdentifier;
use std::fmt;
use std::sync::Arc;

/// Applies a locale read from configuration after the merge phase.
///
/// The configured locale is already a typed value, so this resolver never
/// parses it and reports no parse warning. That removes one failure mode, not
/// all validation: the language-tag parser accepts some text, such as a
/// four-character variant beginning with a digit, that the environment and
/// override paths reject with their byte check. A caller whose configured tag
/// reaches a catalogue path, log, or terminal therefore owns applying that
/// restriction itself, and can name the value's source in its diagnostics.
///
/// Preference order, highest first:
///
/// 1. an explicit override that parses;
/// 2. the configured locale;
/// 3. whatever the primary resolver answers for the merged moment.
///
/// [`boot_locale`](LocaleResolver::boot_locale) always delegates to the
/// primary resolver, because configuration has not merged yet when the boot
/// locale is needed.
///
/// # When this is needed
///
/// A command-line application that reads one merged locale value and passes it
/// to [`merged_locale`](LocaleResolver::merged_locale) as the override does not
/// need this type. It exists for the cases where that value must be carried
/// separately: the flag is kept apart from the file value, a resolver is
/// handed to components that each need the same precedence rule, or
/// `finalize_with(None, resolver)` must still apply a configured locale.
///
/// # Examples
///
/// ```rust
/// use ortho_config::{ConfigLocaleResolver, FixedLocaleResolver, LocaleResolver, langid};
/// use std::sync::Arc;
///
/// let primary: Arc<dyn LocaleResolver> =
///     Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
/// let resolver = ConfigLocaleResolver::new(primary, Some(langid!("ja")));
///
/// // Boot happens before configuration, so only the primary answers.
/// assert_eq!(resolver.boot_locale(), langid!("en-GB"));
/// assert_eq!(resolver.merged_locale(None), langid!("ja"));
/// assert_eq!(resolver.merged_locale(Some("fr-CA")), langid!("fr-CA"));
/// ```
#[derive(Clone)]
pub struct ConfigLocaleResolver {
    /// Resolver that answers the boot moment and breaks the final tie.
    primary: Arc<dyn LocaleResolver>,
    /// Locale read from configuration after the merge phase, when present.
    configured: Option<LanguageIdentifier>,
}

impl ConfigLocaleResolver {
    /// Compose a primary resolver with a configured locale.
    ///
    /// `configured` is the locale the application found in merged
    /// configuration, or `None` when it found none.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ortho_config::{ConfigLocaleResolver, FixedLocaleResolver, LocaleResolver, langid};
    /// use std::sync::Arc;
    ///
    /// let primary: Arc<dyn LocaleResolver> =
    ///     Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
    /// let without_configured = ConfigLocaleResolver::new(primary, None);
    /// assert_eq!(without_configured.merged_locale(None), langid!("en-GB"));
    ///
    /// let primary: Arc<dyn LocaleResolver> =
    ///     Arc::new(FixedLocaleResolver::new(langid!("en-GB")));
    /// let configured = ConfigLocaleResolver::new(primary, Some(langid!("ja")));
    /// assert_eq!(configured.merged_locale(None), langid!("ja"));
    /// ```
    #[must_use]
    pub const fn new(
        primary: Arc<dyn LocaleResolver>,
        configured: Option<LanguageIdentifier>,
    ) -> Self {
        Self {
            primary,
            configured,
        }
    }
}

impl LocaleResolver for ConfigLocaleResolver {
    fn boot_locale(&self) -> LanguageIdentifier {
        self.primary.boot_locale()
    }

    fn merged_locale(&self, explicit: Option<&str>) -> LanguageIdentifier {
        explicit_locale(explicit)
            .or_else(|| self.configured.clone())
            .unwrap_or_else(|| self.primary.merged_locale(None))
    }
}

impl fmt::Debug for ConfigLocaleResolver {
    /// Print the configured locale but not the primary resolver.
    ///
    /// `LocaleResolver` does not require `Debug`, so the primary cannot be
    /// printed without widening the trait. `finish_non_exhaustive` marks the
    /// omission rather than hiding it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConfigLocaleResolver")
            .field("configured", &self.configured)
            .finish_non_exhaustive()
    }
}
