//! POSIX locale interpretation.
//!
//! POSIX names a locale as `language[_territory][.codeset][@modifier]`. Only
//! the language and territory matter here: a codeset is an encoding choice,
//! and a modifier names a script or dialect for which this crate has no table.
//! The interpreter therefore trims the value, takes the text before the first
//! `.` or `@`, trims again — `ja_JP .UTF-8` leaves a trailing space — and reads
//! the result as a language tag.
//!
//! `C` and `POSIX` are not language tags. Both disable localization; the crate
//! maps them to `en-US`, the language its own copy and embedded catalogue are
//! written in.

use super::parse_tag;
use crate::LanguageIdentifier;
use crate::langid;

/// Interpret one environment value as a POSIX locale.
///
/// Returns `None` when the value names no locale, so the caller can consult
/// the next variable rather than treating the value as a choice.
pub(super) fn interpret_posix_locale(value: &str) -> Option<LanguageIdentifier> {
    let base = base_name(value);
    if is_portable_base(base) {
        return Some(langid!("en-US"));
    }
    parse_tag(base)
}

/// Report whether the value's base names the portable locale.
///
/// The check runs on the base, not the whole value, because the portable names
/// accept a codeset and modifier like any other POSIX locale: `C.UTF-8` and
/// `POSIX@x` both disable localization.
pub(super) fn is_portable(value: &str) -> bool {
    is_portable_base(base_name(value))
}

/// Return the language-and-territory text of a POSIX locale value.
///
/// A codeset or modifier never changes which locale a value names, so the text
/// from the first `.` or `@` onwards is discarded. Trimming happens on both
/// sides of that cut so `ja_JP .UTF-8` still reads as `ja_JP`.
fn base_name(value: &str) -> &str {
    value.trim().split(['.', '@']).next().map_or("", str::trim)
}

/// Report whether the trimmed base is exactly one of the portable names.
fn is_portable_base(base: &str) -> bool {
    matches!(base, "C" | "POSIX")
}
