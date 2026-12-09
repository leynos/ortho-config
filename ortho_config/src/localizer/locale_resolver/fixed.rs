//! A locale resolver that fixes the boot locale to one value.

use super::LocaleResolver;
use crate::LanguageIdentifier;

/// Fixes the boot locale to one value.
///
/// This is the resolver for tests and for deployments that are not
/// locale-aware: it removes environment detection without changing anything
/// else. "Fixed" describes the boot locale only. The provided
/// [`LocaleResolver::merged_locale`] still honours an explicit override that
/// parses, because silently discarding the user's stated choice is worse than
/// honouring it; a caller with no override passes `None`.
///
/// # Examples
///
/// ```rust
/// use ortho_config::{FixedLocaleResolver, LocaleResolver, langid};
///
/// let resolver = FixedLocaleResolver::new(langid!("en-GB"));
/// assert_eq!(resolver.boot_locale(), langid!("en-GB"));
/// assert_eq!(resolver.merged_locale(None), langid!("en-GB"));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedLocaleResolver {
    /// Locale returned by [`LocaleResolver::boot_locale`].
    locale: LanguageIdentifier,
}

impl FixedLocaleResolver {
    /// Create a resolver that always boots into `locale`.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ortho_config::{FixedLocaleResolver, LocaleResolver, langid};
    ///
    /// let resolver = FixedLocaleResolver::new(langid!("ja"));
    /// assert_eq!(resolver.boot_locale(), langid!("ja"));
    /// ```
    #[must_use]
    pub const fn new(locale: LanguageIdentifier) -> Self {
        Self { locale }
    }
}

impl LocaleResolver for FixedLocaleResolver {
    fn boot_locale(&self) -> LanguageIdentifier {
        self.locale.clone()
    }
}
