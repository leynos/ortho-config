//! Roff text escaping and formatting utilities.
//!
//! Roff reads a man page one physical line at a time: a line whose first
//! character is `.` or `'` is a request, and every `\` introduces an escape
//! sequence. A newline that reaches the output from untrusted metadata
//! therefore starts a request line of the author's choosing, so each value
//! must be encoded for the syntactic context it lands in.
//!
//! Three encoders cover those contexts, and every renderer sink must use the
//! one that matches it:
//!
//! - [`escape_quoted_arg`] for a macro argument that may legitimately contain
//!   spaces, whether the caller wraps it in double quotes (`.TH "NAME"`) or
//!   passes it as the remainder of the request line (`.SH NAME`).
//! - [`escape_unquoted_arg`] for a single bare token after a macro, such as
//!   the `.UR` target or the `.BR` command name, where whitespace would end
//!   the argument.
//! - [`escape_text`] for body lines, where each line is emitted verbatim apart
//!   from being unable to begin with a control character.
//!
//! All three encode CR and LF, so no value can introduce a request line; the
//! argument encoders keep a value on one line, while [`escape_text`] starts a
//! new output line for each break and protects the beginning of every line.
//!
//! [`bold`] and [`italic`] are font wrappers over [`escape_text`], and the
//! flag and placeholder formatters live in the private `flags` submodule,
//! re-exported here so call sites keep one import path.

mod encoder;
mod flags;

pub(crate) use encoder::has_kept_text;
use encoder::{Encoder, is_dropped_control};

pub use flags::{
    format_flag, format_flag_with_optional_value, format_flag_with_value, format_option,
    value_type_placeholder,
};

/// A metadata value that has not yet been encoded for roff.
///
/// Everything the renderer receives — package metadata, localized strings,
/// links, and command-line values — is untrusted and may contain a request
/// line. Naming that boundary keeps the encoders' signatures honest, and the
/// [`From`] shims let a call site pass the `&str` or `&String` it already
/// holds without a conversion at every site.
#[derive(Clone, Copy, Debug)]
pub struct RawText<'a>(&'a str);

impl<'a> RawText<'a> {
    /// Wraps untrusted text for encoding.
    ///
    /// # Examples
    ///
    /// ```
    /// use cargo_orthohelp::roff::escape::RawText;
    ///
    /// assert_eq!(RawText::new("plain").as_str(), "plain");
    /// ```
    #[must_use]
    pub const fn new(text: &'a str) -> Self {
        Self(text)
    }

    /// Returns the text exactly as it was received.
    #[must_use]
    pub const fn as_str(&self) -> &'a str {
        self.0
    }
}

impl<'a> From<&'a str> for RawText<'a> {
    fn from(text: &'a str) -> Self {
        Self(text)
    }
}

impl<'a> From<&'a String> for RawText<'a> {
    fn from(text: &'a String) -> Self {
        Self(text.as_str())
    }
}

/// Escapes body text so no line can begin with a roff control character.
///
/// Body text is emitted one physical line at a time, and roff reads a line
/// whose first character is `.` or `'` as a request. Every line break
/// therefore starts a new output line whose first character is neutralized,
/// and a lone CR counts as a line break in the same way as LF and CRLF does.
///
/// Handles, on every line:
/// - Backslashes: `\` -> `\\`
/// - Leading `-`: `-` -> `\-` (prevents option interpretation)
/// - Leading `.`: `.` -> `\&.` (prevents request interpretation)
/// - Leading `'`: `'` -> `\&'` (prevents request interpretation)
///
/// A trailing line break is preserved as exactly one newline.
///
/// # Examples
///
/// ```
/// use cargo_orthohelp::roff::escape::escape_text;
///
/// assert_eq!(escape_text("hello"), "hello", "plain text should be unchanged");
/// assert_eq!(
///     escape_text("path\\to\\file"),
///     "path\\\\to\\\\file",
///     "backslashes should be doubled"
/// );
/// assert_eq!(escape_text("-flag"), "\\-flag", "a leading dash should be escaped");
/// assert_eq!(
///     escape_text("first\r.so /etc/passwd"),
///     "first\n\\&.so /etc/passwd",
///     "a CR should start a new neutralized line"
/// );
/// ```
#[must_use]
pub fn escape_text<'a>(text: impl Into<RawText<'a>>) -> String {
    let untrusted = text.into();
    let raw = untrusted.as_str();
    let mut encoder = Encoder::with_capacity(raw.len() + raw.len().div_ceil(8));
    let mut rest = raw;
    let mut is_first_line = true;

    while let Some((line, remainder)) = split_at_line_break(rest) {
        if !is_first_line {
            encoder.push_char('\n');
        }
        encoder.push_escaped_line(line);
        is_first_line = false;
        rest = remainder;

        if rest.is_empty() {
            // The text ended with a line break, and roff output keeps exactly
            // one; any further breaks were consumed as blank lines above.
            encoder.push_char('\n');
            return encoder.into_string();
        }
    }

    if !is_first_line {
        encoder.push_char('\n');
    }
    encoder.push_escaped_line(rest);
    encoder.into_string()
}

/// Splits text after its first LF, CRLF or lone CR.
///
/// Returns the line without its terminator and the text that follows it, or
/// `None` when the text holds no further line break.
fn split_at_line_break(text: &str) -> Option<(&str, &str)> {
    let index = text.find(['\n', '\r'])?;
    // `find` reports a character boundary, so `split_at` cannot panic here.
    let (line, tail) = text.split_at(index);
    let break_len = usize::from(tail.starts_with("\r\n")) + 1;
    let (_, remainder) = tail.split_at(break_len);
    Some((line, remainder))
}

/// Escapes one macro argument that may contain spaces.
///
/// Use this for a value that occupies a whole macro slot: inside double quotes
/// such as `.TH "NAME" "1" "DATE"`, or unquoted as the remainder of the
/// request line such as `.SH NAME`. Spaces survive because roff keeps a
/// quoted slot together and reads an unquoted heading as the rest of the line,
/// so a multi-word heading still renders as one heading.
///
/// Handles:
/// - CR and LF: each becomes a single space, so the value stays on one
///   physical line and cannot start a new request
/// - Backslashes: `\` -> `\(rs`, a glyph that survives the extra layer of
///   interpretation a macro argument receives
/// - Double quotes: `"` -> `\(dq`
/// - Other control characters: dropped, because groff discards them while
///   reading and they would otherwise hide the character that follows
///
/// # Examples
///
/// ```
/// use cargo_orthohelp::roff::escape::escape_quoted_arg;
///
/// assert_eq!(escape_quoted_arg("My App"), "My App", "spaces should survive");
/// assert_eq!(
///     escape_quoted_arg("say \"hi\""),
///     "say \\(dqhi\\(dq",
///     "quotes should be encoded"
/// );
/// assert_eq!(
///     escape_quoted_arg("2026-01-31\n.tm injected"),
///     "2026-01-31 .tm injected",
///     "a line break should collapse to a space"
/// );
/// assert_eq!(
///     escape_quoted_arg("My\0App"),
///     "MyApp",
///     "a discarded control character should be dropped"
/// );
/// ```
#[must_use]
pub fn escape_quoted_arg<'a>(text: impl Into<RawText<'a>>) -> String {
    let untrusted = text.into();
    let raw = untrusted.as_str();
    let mut encoder = Encoder::with_capacity(raw.len() + raw.len().div_ceil(8));
    for ch in raw.chars() {
        encoder.push_quoted_char(ch);
    }
    encoder.into_string()
}

/// Escapes a value that must stay a single unquoted macro argument.
///
/// Use this for a bare token after a macro, such as the `.UR` target or the
/// `.BR` command name, where roff ends the argument at the first space.
///
/// Handles:
/// - CR, LF, spaces and tabs: each becomes `\ `, an unpaddable space, so the
///   value stays one argument and cannot start a new request
/// - Backslashes: `\` -> `\(rs`, a glyph that survives the extra layer of
///   interpretation a macro argument receives
/// - Double quotes: `"` -> `\(dq`, so a quote can never open a quoted string
/// - A leading `.` or `'`: prefixed with `\&`, a zero-width character, so even
///   a value moved to the start of a line cannot become a request
/// - Other control characters: dropped before the leading-character check, so
///   one cannot hide a `.` or `'` that groff would then act on
///
/// # Examples
///
/// ```
/// use cargo_orthohelp::roff::escape::escape_unquoted_arg;
///
/// assert_eq!(
///     escape_unquoted_arg("my-app"),
///     "my-app",
///     "a plain token should be unchanged"
/// );
/// assert_eq!(
///     escape_unquoted_arg("two words"),
///     "two\\ words",
///     "a space should be encoded"
/// );
/// assert_eq!(
///     escape_unquoted_arg(".hidden"),
///     "\\&.hidden",
///     "a leading dot should be neutralized"
/// );
/// assert_eq!(
///     escape_unquoted_arg("\0.so /etc/passwd"),
///     "\\&.so\\ /etc/passwd",
///     "a NUL should not hide the leading dot"
/// );
/// assert_eq!(
///     escape_unquoted_arg("a\\b"),
///     "a\\(rsb",
///     "a backslash should become a glyph"
/// );
/// ```
#[must_use]
pub fn escape_unquoted_arg<'a>(text: impl Into<RawText<'a>>) -> String {
    let untrusted = text.into();
    let raw = untrusted.as_str();
    let mut encoder = Encoder::with_capacity(raw.len() + raw.len().div_ceil(8));
    // The leading check follows what has been *emitted*, not the source
    // offset: a dropped control character must not shift the dot or quote out
    // of the leading position.
    let mut is_first = true;

    for ch in raw.chars().filter(|ch| !is_dropped_control(*ch)) {
        encoder.push_unquoted_char(ch, is_first);
        is_first = false;
    }
    encoder.into_string()
}

/// Formats text as bold using inline font escapes.
///
/// The text is escaped before formatting to prevent roff control character issues.
///
/// # Examples
///
/// ```
/// use cargo_orthohelp::roff::escape::bold;
///
/// assert_eq!(bold("text"), "\\fBtext\\fR");
/// assert_eq!(bold("path\\to"), "\\fBpath\\\\to\\fR");
/// ```
#[must_use]
pub fn bold<'a>(text: impl Into<RawText<'a>>) -> String {
    let escaped = escape_text(text);
    format!("\\fB{escaped}\\fR")
}

/// Formats text as italic using inline font escapes.
///
/// The text is escaped before formatting to prevent roff control character issues.
///
/// # Examples
///
/// ```
/// use cargo_orthohelp::roff::escape::italic;
///
/// assert_eq!(italic("text"), "\\fItext\\fR");
/// assert_eq!(italic("path\\to"), "\\fIpath\\\\to\\fR");
/// ```
#[must_use]
pub fn italic<'a>(text: impl Into<RawText<'a>>) -> String {
    let escaped = escape_text(text);
    format!("\\fI{escaped}\\fR")
}

#[cfg(test)]
mod property_tests;
#[cfg(test)]
mod tests;
