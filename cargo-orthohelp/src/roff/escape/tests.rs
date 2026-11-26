//! Unit tests for roff escaping.
//!
//! Each encoder is pinned in three directions: ordinary text keeps its
//! meaning, metacharacters are neutralized, and adversarial payloads cannot
//! start a request line or leave a raw line break behind.

use super::*;
use rstest::rstest;

/// Reports whether any line would be read by roff as a request.
///
/// A line is a request when its first character is `.` or `'`. Encoded text
/// may still contain newlines, so every line is checked rather than only the
/// first.
pub(super) fn starts_a_request_line<'a>(rendered: impl Into<RawText<'a>>) -> bool {
    rendered
        .into()
        .as_str()
        .lines()
        .any(|line| line.starts_with(['.', '\'']))
}

/// Payloads that try to introduce a roff request line.
const INJECTION_PAYLOADS: &[&str] = &[
    "\n.so /etc/passwd",
    "\n.tm injected",
    "\r.tm injected",
    "\r\n.tm injected",
    "value\n.so /etc/passwd\n.tm injected",
    "'tm injected",
    ".so /etc/passwd",
    // groff discards these bytes while reading, so a leading one would hide
    // the `.` or `'` behind it and let the request run.
    "\0.tm injected",
    "\u{0b}.so /etc/passwd",
    "\u{1f}'tm injected",
];

#[rstest]
// Text: ordinary escaping, line breaks, trailing breaks, and controls groff
// discards. groff 1.23 does not treat a lone CR as a line break: it warns
// about an invalid input character and drops it, so treating a CR as a break
// keeps the encoded bytes valid for every processor and stops a CR-separated
// request from reappearing as text.
#[case(EncodedSlot::Text, RawText::new("hello"), RawText::new("hello"))]
#[case(
    EncodedSlot::Text,
    RawText::new("path\\to\\file"),
    RawText::new("path\\\\to\\\\file")
)]
#[case(EncodedSlot::Text, RawText::new("-flag"), RawText::new("\\-flag"))]
#[case(EncodedSlot::Text, RawText::new(".macro"), RawText::new("\\&.macro"))]
#[case(EncodedSlot::Text, RawText::new("'quote"), RawText::new("\\&'quote"))]
#[case(
    EncodedSlot::Text,
    RawText::new("normal-dash"),
    RawText::new("normal-dash")
)]
#[case(EncodedSlot::Text, RawText::new("a.period"), RawText::new("a.period"))]
#[case(EncodedSlot::Text, RawText::new("hello\n"), RawText::new("hello\n"))]
#[case(EncodedSlot::Text, RawText::new("hello\r"), RawText::new("hello\n"))]
#[case(
    EncodedSlot::Text,
    RawText::new("first\rsecond"),
    RawText::new("first\nsecond")
)]
#[case(
    EncodedSlot::Text,
    RawText::new("first\r\nsecond"),
    RawText::new("first\nsecond")
)]
#[case(
    EncodedSlot::Text,
    RawText::new("first\nsecond"),
    RawText::new("first\nsecond")
)]
#[case(
    EncodedSlot::Text,
    RawText::new("first\r.tm injected"),
    RawText::new("first\n\\&.tm injected")
)]
#[case(
    EncodedSlot::Text,
    RawText::new("first\r'tm injected"),
    RawText::new("first\n\\&'tm injected")
)]
#[case(EncodedSlot::Text, RawText::new("a\n\nb"), RawText::new("a\n\nb"))]
#[case(
    EncodedSlot::Text,
    RawText::new("\0.so /etc/passwd"),
    RawText::new("\\&.so /etc/passwd")
)]
#[case(
    EncodedSlot::Text,
    RawText::new("\u{0b}.tm injected"),
    RawText::new("\\&.tm injected")
)]
#[case(
    EncodedSlot::Text,
    RawText::new("\u{1f}'tm injected"),
    RawText::new("\\&'tm injected")
)]
#[case(EncodedSlot::Text, RawText::new("a\u{0}b"), RawText::new("ab"))]
// Quoted argument: spaces survive, and the extra interpretation layer a macro
// argument receives is what the `\(rs` and `\(dq` glyphs answer.
#[case(EncodedSlot::Quoted, RawText::new("hello"), RawText::new("hello"))]
#[case(
    EncodedSlot::Quoted,
    RawText::new("path\\to\\file"),
    RawText::new("path\\(rsto\\(rsfile")
)]
#[case(
    EncodedSlot::Quoted,
    RawText::new("with \"quotes\""),
    RawText::new("with \\(dqquotes\\(dq")
)]
#[case(
    EncodedSlot::Quoted,
    RawText::new("mixed\\and\"both"),
    RawText::new("mixed\\(rsand\\(dqboth")
)]
#[case(
    EncodedSlot::Quoted,
    RawText::new("2026-01-31\n.tm injected"),
    RawText::new("2026-01-31 .tm injected")
)]
#[case(
    EncodedSlot::Quoted,
    RawText::new("line\r.so /etc/passwd"),
    RawText::new("line .so /etc/passwd")
)]
#[case(
    EncodedSlot::Quoted,
    RawText::new(".leading"),
    RawText::new(".leading")
)]
#[case(EncodedSlot::Quoted, RawText::new("a\0b"), RawText::new("ab"))]
// Unquoted argument: one bare token, so whitespace is encoded and a leading
// `.` or `'` is guarded.
#[case(EncodedSlot::Unquoted, RawText::new("plain"), RawText::new("plain"))]
#[case(
    EncodedSlot::Unquoted,
    RawText::new("two words"),
    RawText::new("two\\ words")
)]
#[case(
    EncodedSlot::Unquoted,
    RawText::new("tab\there"),
    RawText::new("tab\\ here")
)]
#[case(
    EncodedSlot::Unquoted,
    RawText::new("line\nbreak"),
    RawText::new("line\\ break")
)]
#[case(
    EncodedSlot::Unquoted,
    RawText::new("line\rbreak"),
    RawText::new("line\\ break")
)]
#[case(
    EncodedSlot::Unquoted,
    RawText::new(".hidden"),
    RawText::new("\\&.hidden")
)]
#[case(
    EncodedSlot::Unquoted,
    RawText::new("'quote"),
    RawText::new("\\&'quote")
)]
#[case(
    EncodedSlot::Unquoted,
    RawText::new("back\\slash"),
    RawText::new("back\\(rsslash")
)]
#[case(
    EncodedSlot::Unquoted,
    RawText::new("say \"hi\""),
    RawText::new("say\\ \\(dqhi\\(dq")
)]
#[case(
    EncodedSlot::Unquoted,
    RawText::new("\"quoted"),
    RawText::new("\\(dqquoted")
)]
#[case(
    EncodedSlot::Unquoted,
    RawText::new("\0.hidden"),
    RawText::new("\\&.hidden")
)]
#[case(
    EncodedSlot::Unquoted,
    RawText::new("\u{0b}'quote"),
    RawText::new("\\&'quote")
)]
#[case(EncodedSlot::Unquoted, RawText::new("a.b"), RawText::new("a.b"))]
#[case(EncodedSlot::Unquoted, RawText::new("a'b"), RawText::new("a'b"))]
fn encoders_produce_the_documented_encodings(
    #[case] slot: EncodedSlot,
    #[case] input: RawText<'static>,
    #[case] expected: RawText<'static>,
) {
    assert_eq!(
        slot.encode(input),
        expected.as_str(),
        "the {slot:?} slot should encode {input:?} as {expected:?}"
    );
}

#[rstest]
fn escape_text_handles_multiline() {
    let input = "-first\n.second\n'third";
    let expected = "\\-first\n\\&.second\n\\&'third";
    assert_eq!(
        escape_text(input),
        expected,
        "each line should neutralize its own leading character"
    );
}

#[rstest]
#[case(RawText::new("single line"))]
#[case(RawText::new("a\nb"))]
#[case(RawText::new("a\rb"))]
#[case(RawText::new("a\r\nb"))]
fn escape_quoted_arg_collapses_line_breaks(#[case] payload: RawText<'static>) {
    let escaped = escape_quoted_arg(payload);
    assert!(
        !escaped.contains(['\n', '\r']),
        "a quoted argument must stay on one line: {escaped:?}"
    );
}

/// A syntactic slot the injection payloads are encoded for.
#[derive(Clone, Copy, Debug)]
enum EncodedSlot {
    Quoted,
    Unquoted,
    Text,
}

impl EncodedSlot {
    /// Encodes `text` with this slot's encoder.
    fn encode<'a>(self, text: impl Into<RawText<'a>>) -> String {
        let untrusted = text.into();
        match self {
            Self::Quoted => escape_quoted_arg(untrusted),
            Self::Unquoted => escape_unquoted_arg(untrusted),
            Self::Text => escape_text(untrusted),
        }
    }

    /// Reports whether the value must stay on one line.
    ///
    /// A quoted slot ends at its delimiter and an unquoted slot ends at
    /// whitespace, so a line break inside either would split the argument.
    const fn is_single_line(self) -> bool {
        matches!(self, Self::Quoted | Self::Unquoted)
    }

    /// Reports whether the encoded value can begin a request line.
    ///
    /// A quoted slot cannot, because its delimiters keep the value inside the
    /// macro invocation; the other two slots can, so they must be neutralized.
    const fn can_begin_a_line(self) -> bool {
        matches!(self, Self::Unquoted | Self::Text)
    }
}

#[rstest]
#[case(EncodedSlot::Quoted)]
#[case(EncodedSlot::Unquoted)]
#[case(EncodedSlot::Text)]
fn every_encoder_neutralizes_every_payload(#[case] slot: EncodedSlot) {
    for payload in INJECTION_PAYLOADS {
        let escaped = slot.encode(*payload);
        assert!(
            !escaped.contains('\r'),
            "the {slot:?} slot kept a raw CR for {payload:?}: {escaped:?}"
        );
        if slot.is_single_line() {
            assert!(
                !escaped.contains('\n'),
                "the {slot:?} slot spanned lines for {payload:?}: {escaped:?}"
            );
        }
        if slot.can_begin_a_line() {
            assert!(
                !starts_a_request_line(&escaped),
                "the {slot:?} slot became a request line for {payload:?}: {escaped:?}"
            );
        }
        assert!(
            !escaped.chars().any(|ch| ch.is_control() && ch != '\n'),
            "the {slot:?} slot kept a control character for {payload:?}: {escaped:?}"
        );
    }
}

/// A font wrapper around [`escape_text`].
#[derive(Clone, Copy, Debug)]
enum FontWrapper {
    Bold,
    Italic,
}

impl FontWrapper {
    /// Wraps `text` in this font.
    fn wrap<'a>(self, text: impl Into<RawText<'a>>) -> String {
        let untrusted = text.into();
        match self {
            Self::Bold => bold(untrusted),
            Self::Italic => italic(untrusted),
        }
    }

    /// Returns the escape sequence that selects this font.
    const fn escape(self) -> &'static str {
        match self {
            Self::Bold => "\\fB",
            Self::Italic => "\\fI",
        }
    }
}

#[rstest]
#[case(FontWrapper::Bold)]
#[case(FontWrapper::Italic)]
fn font_wrappers_escape_text(#[case] font: FontWrapper) {
    let escape = font.escape();
    assert_eq!(
        font.wrap("text"),
        format!("{escape}text\\fR"),
        "the {font:?} wrapper should wrap plain text"
    );
    assert_eq!(
        font.wrap("path\\to"),
        format!("{escape}path\\\\to\\fR"),
        "the {font:?} wrapper should escape backslashes"
    );
}

