//! The output accumulator shared by the roff encoders.
//!
//! Each encoder walks its input once and appends to the same kind of buffer.
//! Naming that buffer, and its append operations, keeps the roff meaning of
//! each write in the method name rather than in a comment beside a bare
//! `String` call. The accumulator also decides which characters groff would
//! discard, because that decision must match what the processor does before it
//! looks for a request line.

/// Returns whether `ch` is a control character the encoders drop.
///
/// Groff deletes an invalid input character (NUL, vertical tab, most C0
/// controls, DEL, and C1 controls) while reading, *before* it decides whether
/// the line starts a request. Emitting such a byte at the start of a line
/// therefore hides the real first character: for `\0.tm evil`, groff drops
/// the NUL and then executes `.tm`. Dropping the same characters ourselves
/// keeps the leading-character check pointed at the character groff will
/// actually see. A tab is legitimate in verbatim text, and LF and CR are line
/// breaks the encoders handle before this predicate applies.
pub(super) fn is_dropped_control(ch: char) -> bool {
    ch.is_control() && !matches!(ch, '\t' | '\n' | '\r')
}

/// Reports whether `text` holds a character the encoders keep.
///
/// A value made only of the control characters groff discards encodes to
/// nothing, so it is as unusable as an absent one.
pub(super) fn has_kept_text(text: &str) -> bool {
    text.chars().any(|ch| !is_dropped_control(ch))
}

/// Accumulates one encoded roff fragment.
///
/// The append helpers are methods so each one names the roff meaning of what
/// it writes — an escape, a leading-control guard, a collapsed squote — rather
/// than taking a bare buffer parameter that says nothing about the encoding.
pub(super) struct Encoder {
    /// The encoded fragment so far.
    out: String,
}

impl Encoder {
    /// Creates an encoder sized for an input of the given length.
    pub(super) fn with_capacity(capacity: usize) -> Self {
        Self {
            out: String::with_capacity(capacity),
        }
    }

    /// Returns the encoded fragment.
    pub(super) fn into_string(self) -> String {
        self.out
    }

    /// Appends one character unchanged.
    pub(super) fn push_char(&mut self, ch: char) {
        self.out.push(ch);
    }

    /// Appends a fixed escape sequence.
    fn push_str(&mut self, text: &str) {
        self.out.push_str(text);
    }

    /// Appends one character of a quoted macro argument.
    pub(super) fn push_quoted_char(&mut self, ch: char) {
        match ch {
            // A macro argument is interpreted once more than body text, which
            // would turn `\\` back into an escape. The glyph survives that
            // extra layer as a literal backslash.
            '\\' => self.push_str("\\(rs"),
            '"' => self.push_str("\\(dq"),
            '\n' | '\r' => self.push_char(' '),
            dropped if is_dropped_control(dropped) => {}
            _ => self.push_char(ch),
        }
    }

    /// Appends one character of a single-token macro argument.
    ///
    /// `is_first` reports whether nothing has been emitted yet, so a `.` or
    /// `'` that opens the *output* is guarded even when a discarded control
    /// character preceded it in the source.
    pub(super) fn push_unquoted_char(&mut self, ch: char, is_first: bool) {
        match ch {
            '\n' | '\r' | ' ' | '\t' => self.push_str("\\ "),
            // See `push_quoted_char`: a bare doubled backslash would be
            // interpreted as an escape inside a macro argument.
            '\\' => self.push_str("\\(rs"),
            '"' => self.push_str("\\(dq"),
            '.' | '\'' if is_first => {
                self.push_str("\\&");
                self.push_char(ch);
            }
            _ => self.push_char(ch),
        }
    }

    /// Appends one body line, guarding its first surviving character.
    pub(super) fn push_escaped_line(&mut self, line: &str) {
        let mut chars = line.chars().filter(|ch| !is_dropped_control(*ch));

        if let Some(first) = chars.next()
            && !self.push_escaped_leading_char(first)
        {
            self.push_escaped_char(first);
        }

        for ch in chars {
            self.push_escaped_char(ch);
        }
    }

    /// Writes a roff-safe form for a special first character and reports
    /// whether it handled it.
    fn push_escaped_leading_char(&mut self, ch: char) -> bool {
        match ch {
            '-' => {
                self.push_str("\\-");
                true
            }
            '.' => {
                self.push_str("\\&.");
                true
            }
            '\'' => {
                self.push_str("\\&'");
                true
            }
            _ => false,
        }
    }

    /// Appends one body character, escaping backslashes so input cannot
    /// introduce a roff escape.
    fn push_escaped_char(&mut self, ch: char) {
        match ch {
            '\\' => self.push_str("\\\\"),
            _ => self.push_char(ch),
        }
    }
}
