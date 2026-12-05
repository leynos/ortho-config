//! Locale resolution for command-line applications.
//!
//! An application chooses its locale twice: before parsing, so a parse error
//! can already be translated, and after configuration has merged, so a locale
//! flag or configuration value can take effect. [`LocaleResolver`] names both
//! moments, and the shipped implementations cover the common sources.
//!
//! Environment detection is opt-in and lives in [`EnvLocaleResolver`]; nothing
//! in this crate constructs one on a caller's behalf. Applications that embed
//! a long-running process with its own notion of the user's locale may
//! implement the trait instead.
//!
//! # Examples
//!
//! ```rust
//! use ortho_config::{FixedLocaleResolver, LocaleResolver, langid};
//!
//! let resolver = FixedLocaleResolver::new(langid!("en-GB"));
//! assert_eq!(resolver.boot_locale(), langid!("en-GB"));
//! assert_eq!(resolver.merged_locale(Some("ja-JP")), langid!("ja-JP"));
//! ```

mod configured;
mod environment;
mod fixed;
mod posix;

pub use configured::ConfigLocaleResolver;
pub use environment::EnvLocaleResolver;
pub use fixed::FixedLocaleResolver;

use crate::LanguageIdentifier;
use std::str::FromStr;

/// Event recording that an explicit override could not be parsed.
const OVERRIDE_REJECTED_EVENT: &str = "locale.override_rejected";

/// Chooses the locale for an application's command-line surface.
///
/// A resolver answers two questions:
///
/// - [`boot_locale`](LocaleResolver::boot_locale) is asked before any flag is
///   parsed, because a parse error must be renderable in the locale the user
///   asked for even when the request itself is unparsable.
/// - [`merged_locale`](LocaleResolver::merged_locale) is asked once
///   configuration has merged, so a `--locale` flag or a configured value can
///   take effect.
///
/// The trait is object-safe, so a resolver can be held as
/// `Arc<dyn LocaleResolver>`. It is deliberately not sealed: an application
/// whose locale comes from somewhere this crate does not know about is
/// entitled to its own implementation.
///
/// # Implementing a resolver
///
/// A custom resolver should normally override only
/// [`boot_locale`](LocaleResolver::boot_locale). The provided
/// [`merged_locale`](LocaleResolver::merged_locale) already honours an explicit
/// override, ignores a blank or unparsable one, and reports a rejected one with
/// a warning event; overriding it without repeating those rules loses
/// behaviour applications rely on.
///
/// A resolver may return a different boot locale on each call — for example
/// one that re-reads a live environment. A caller therefore resolves the boot
/// locale once and keeps the result for the lifetime of the handle that uses
/// it, rather than assuming two calls agree.
///
/// # Examples
///
/// A resolver that fixes both moments to one locale:
///
/// ```rust
/// use ortho_config::{LanguageIdentifier, LocaleResolver, langid};
///
/// struct AlwaysJapanese;
///
/// impl LocaleResolver for AlwaysJapanese {
///     fn boot_locale(&self) -> LanguageIdentifier {
///         langid!("ja")
///     }
/// }
///
/// let resolver = AlwaysJapanese;
/// assert_eq!(resolver.merged_locale(None), langid!("ja"));
/// // An explicit override that parses still wins.
/// assert_eq!(resolver.merged_locale(Some("fr-CA")), langid!("fr-CA"));
/// ```
pub trait LocaleResolver: Send + Sync {
    /// Return the locale to use before any command-line flag is parsed.
    ///
    /// This answer is the fallback the merge phase starts from, so it must not
    /// depend on configuration that has not been loaded yet.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ortho_config::{FixedLocaleResolver, LocaleResolver, langid};
    ///
    /// let resolver = FixedLocaleResolver::new(langid!("en-GB"));
    /// assert_eq!(resolver.boot_locale(), langid!("en-GB"));
    /// ```
    #[must_use]
    fn boot_locale(&self) -> LanguageIdentifier;

    /// Return the locale to use after configuration has merged.
    ///
    /// `explicit` is an override supplied by the application, typically a
    /// `--locale` flag or a value read from configuration. It is trimmed and
    /// parsed as a language tag; POSIX suffix rules such as `.UTF-8` do not
    /// apply to an override.
    ///
    /// A blank override counts as no override. An unparsable override also
    /// counts as no override, and emits a warning `locale.override_rejected`
    /// event without the offending text, because the user's stated intent is
    /// being discarded. Neither case is an error: an application that wants to
    /// reject a bad flag should validate it at its own boundary.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ortho_config::{FixedLocaleResolver, LocaleResolver, langid};
    ///
    /// let resolver = FixedLocaleResolver::new(langid!("en-GB"));
    /// assert_eq!(resolver.merged_locale(Some("fr-CA")), langid!("fr-CA"));
    /// assert_eq!(resolver.merged_locale(None), langid!("en-GB"));
    /// assert_eq!(resolver.merged_locale(Some("not_a_locale!")), langid!("en-GB"));
    /// ```
    #[must_use]
    fn merged_locale(&self, explicit: Option<&str>) -> LanguageIdentifier {
        explicit_locale(explicit).unwrap_or_else(|| self.boot_locale())
    }
}

/// Parse an explicit override, warning when it names no locale.
///
/// The override is trimmed because a value assembled by a shell or a
/// configuration front end often carries surrounding whitespace; the design's
/// rule that a suffix never matters applies only to POSIX environment values,
/// so no suffix is stripped here.
fn explicit_locale(explicit: Option<&str>) -> Option<LanguageIdentifier> {
    let text = explicit?.trim();
    if text.is_empty() {
        return None;
    }
    let parsed = parse_tag(text);
    if parsed.is_none() {
        warn_override_rejected();
    }
    parsed
}

/// Parse a language tag after rejecting text no tag may contain.
///
/// `unic-langid` accepts punctuation and control bytes in some subtags, and a
/// locale reaches catalogue paths, logs, and terminals downstream. Restricting
/// the text to ASCII letters, digits, `-`, and `_` first keeps those surfaces
/// free of anything that is not a language tag, while still accepting the
/// POSIX spelling `ja_JP` that the parser itself treats as `ja-JP`.
fn parse_tag(text: &str) -> Option<LanguageIdentifier> {
    if !text.bytes().all(is_tag_byte) {
        return None;
    }
    LanguageIdentifier::from_str(text).ok()
}

/// Report one rejected override without recording the rejected text.
///
/// The offered value is user data: it may be a mistyped secret or contain
/// control characters, so the event names the decision and nothing else.
fn warn_override_rejected() {
    tracing::warn!(
        event = OVERRIDE_REJECTED_EVENT,
        "unparsable locale override ignored"
    );
}

/// Report whether one byte may appear in a language tag.
const fn is_tag_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'
}

#[cfg(test)]
#[path = "posix_property_tests.rs"]
mod property_tests;
#[cfg(test)]
#[path = "posix_tests.rs"]
mod tests;
