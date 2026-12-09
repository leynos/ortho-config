//! Environment-backed locale resolution.
//!
//! POSIX fixes the order in which locale variables decide: `LC_ALL` first, then
//! the message-category variable `LC_MESSAGES`, then `LANG`. The first variable
//! that names a usable locale wins; an unset, blank, non-Unicode, or
//! unrecognized value does not decide, so the next variable is consulted.
//!
//! Reading goes through [`EnvSource`](crate::EnvSource) by exact name, never
//! through the process directly, and never by enumeration. The resolver holds
//! the source rather than a snapshot, so a later call observes a changed
//! source; a caller that needs one stable answer must keep the first result.

use super::LocaleResolver;
use super::posix::{interpret_posix_locale, is_portable};
use crate::LanguageIdentifier;
use crate::env_source::{SharedEnvSource, process_env_source};
use crate::langid;
use std::ffi::OsString;

/// Variables consulted, in POSIX precedence order.
const LOCALE_VARIABLES: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];

/// Decision label used when no variable named a locale.
const VARIABLE_NONE: &str = "none";

/// Form label for a value that held a language tag.
const FORM_TAG: &str = "tag";

/// Form label for a value that held a portable locale name.
const FORM_PORTABLE: &str = "portable";

/// Form label for the built-in fallback.
const FORM_FALLBACK: &str = "fallback";

/// Reason label for a value that was not valid Unicode.
const REASON_NON_UNICODE: &str = "non_unicode";

/// Reason label for a value that named no locale.
const REASON_UNRECOGNIZED: &str = "unrecognized";

/// The locale named by the live process environment.
///
/// The resolver consults `LC_ALL`, then `LC_MESSAGES`, then `LANG`, and falls
/// back to `en-US` when none of them names a locale. A value is interpreted as
/// a POSIX locale: `ja_JP.UTF-8` becomes `ja-JP`, a trailing modifier is
/// discarded, and the portable names `C` and `POSIX` mean `en-US`.
///
/// # This resolver is opt-in
///
/// Nothing in this crate constructs an environment-backed resolver on an
/// application's behalf, and the type deliberately has no [`Default`]
/// implementation. Reading the process environment is the right default for an
/// interactive command but the wrong one for a daemon that serves several
/// users, an embedded interface without a process environment, or a Windows
/// service whose environment belongs to the service manager. Those callers
/// should implement [`LocaleResolver`] against their own source of truth.
///
/// # Examples
///
/// ```rust
/// use ortho_config::{EnvLocaleResolver, LocaleResolver, MapEnv};
/// use std::sync::Arc;
///
/// let env = Arc::new(MapEnv::new().with_var("LANG", "ja_JP.UTF-8"));
/// let resolver = EnvLocaleResolver::new(env);
///
/// assert_eq!(resolver.boot_locale().to_string(), "ja-JP");
/// assert_eq!(resolver.merged_locale(Some("en-GB")).to_string(), "en-GB");
/// assert_eq!(resolver.merged_locale(None).to_string(), "ja-JP");
/// ```
#[derive(Debug, Clone)]
pub struct EnvLocaleResolver {
    /// Environment consulted afresh on every boot-locale call.
    env: SharedEnvSource,
}

impl EnvLocaleResolver {
    /// Create a resolver over an injected environment.
    ///
    /// Use this constructor in tests and in applications that already own an
    /// [`EnvSource`](crate::EnvSource), so locale detection observes the same
    /// injected source as the rest of configuration loading.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ortho_config::{EnvLocaleResolver, LocaleResolver, MapEnv};
    /// use std::sync::Arc;
    ///
    /// let env = Arc::new(
    ///     MapEnv::new()
    ///         .with_var("LC_ALL", "C.UTF-8")
    ///         .with_var("LANG", "ja_JP.UTF-8"),
    /// );
    /// let resolver = EnvLocaleResolver::new(env);
    ///
    /// // LC_ALL decides even though it names the portable locale.
    /// assert_eq!(resolver.boot_locale().to_string(), "en-US");
    /// ```
    #[must_use]
    pub const fn new(env: SharedEnvSource) -> Self {
        Self { env }
    }

    /// Create a resolver over the live process environment.
    ///
    /// This is the only process-backed constructor, so the choice to read the
    /// ambient environment is visible at the call site.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ortho_config::{EnvLocaleResolver, LocaleResolver};
    ///
    /// let resolver = EnvLocaleResolver::from_process_env();
    /// // The answer depends on the host; calling it must simply not fail.
    /// let _locale = resolver.boot_locale();
    /// ```
    #[must_use]
    pub fn from_process_env() -> Self {
        Self::new(process_env_source())
    }
}

impl LocaleResolver for EnvLocaleResolver {
    fn boot_locale(&self) -> LanguageIdentifier {
        for variable in LOCALE_VARIABLES {
            match read_variable(self.env.get(variable)) {
                Reading::Unset | Reading::Blank => {}
                Reading::NonUnicode => record_ignored(variable, REASON_NON_UNICODE),
                Reading::Unrecognized => record_ignored(variable, REASON_UNRECOGNIZED),
                Reading::Usable { locale, form } => {
                    record_boot(variable, form);
                    return locale;
                }
            }
        }
        record_boot(VARIABLE_NONE, FORM_FALLBACK);
        langid!("en-US")
    }
}

/// The locale named by one environment value.
enum Reading {
    /// The variable is unset.
    Unset,
    /// The variable holds only whitespace, so POSIX treats it as unset.
    Blank,
    /// The variable's value is not valid Unicode.
    NonUnicode,
    /// The variable holds text that names no locale.
    Unrecognized,
    /// The variable names a locale.
    Usable {
        /// Locale the value names.
        locale: LanguageIdentifier,
        /// Whether the value used a language tag or a portable name.
        form: &'static str,
    },
}

/// Classify one environment value without recording it.
fn read_variable(value: Option<OsString>) -> Reading {
    let Some(native) = value else {
        return Reading::Unset;
    };
    let Some(text) = native.to_str() else {
        // A lossy decode could turn an unrelated byte sequence into a usable
        // tag, so a non-Unicode value is never interpreted.
        return Reading::NonUnicode;
    };
    if text.trim().is_empty() {
        return Reading::Blank;
    }
    interpret_posix_locale(text).map_or(Reading::Unrecognized, |locale| Reading::Usable {
        locale,
        form: if is_portable(text) {
            FORM_PORTABLE
        } else {
            FORM_TAG
        },
    })
}

/// Record which variable decided the boot locale and in what form.
///
/// The event names the decision, never the value: environment values are user
/// data and may be secret-shaped.
fn record_boot(variable: &'static str, form: &'static str) {
    tracing::debug!(
        event = "locale.boot_resolved",
        variable,
        form,
        "boot locale resolved"
    );
}

/// Record one non-empty variable that named no locale.
///
/// An unset or blank variable is not reported: it asked for nothing, so there
/// is no decision to explain. The reason is a closed label, not the value.
fn record_ignored(variable: &'static str, reason: &'static str) {
    tracing::debug!(
        event = "locale.variable_ignored",
        variable,
        reason,
        "locale variable ignored"
    );
}
