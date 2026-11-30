//! The request-line oracle shared by the adversarial renderer tests.
//!
//! A page is judged by the sequence of request names it emits. The sequence,
//! not an allowlist of names, is compared with a benign twin rendered from the
//! same metadata shape, so an injected request adds a name even when the
//! renderer legitimately uses that name elsewhere. Groff discards some input
//! bytes before deciding whether a line starts a request, and the oracle
//! applies the same rule.

use cargo_orthohelp::roff::escape::RawText;

/// Returns whether `ch` is a control character groff discards while reading.
///
/// This mirrors the encoder's own rule. The oracle must apply it, because a
/// line that begins with a discarded byte is judged by groff on its *next*
/// character: `\0.so /etc/passwd` is read as the `.so` request. A naive
/// first-character check would accept that line and the test would pass while
/// the page was exploitable.
fn is_discarded_by_groff(ch: char) -> bool {
    ch.is_control() && !matches!(ch, '\t' | '\n' | '\r')
}

/// Returns the line as groff would see it, with discarded characters removed.
pub(super) fn as_groff_reads_it<'a>(line: impl Into<RawText<'a>>) -> String {
    line.into()
        .as_str()
        .chars()
        .filter(|ch| !is_discarded_by_groff(*ch))
        .collect()
}

/// Returns the request name each request line starts with, in order.
///
/// The sequence, not the set, is compared: the renderer emits some requests
/// more than once, so a repeated `.SH` is as much a defect as an unknown one.
pub(super) fn request_names<'a>(rendered: impl Into<RawText<'a>>) -> Vec<String> {
    rendered
        .into()
        .as_str()
        .lines()
        .filter_map(|line| {
            let seen = as_groff_reads_it(line);
            if !seen.starts_with(['.', '\'']) {
                return None;
            }
            Some(seen.split_whitespace().next().unwrap_or(&seen).to_owned())
        })
        .collect()
}

/// Asserts that the page emits exactly the requests of its benign twin.
pub(super) fn assert_same_request_sequence<'a>(
    benign: impl Into<RawText<'a>>,
    rendered: impl Into<RawText<'a>>,
) {
    let benign_text = benign.into();
    let rendered_text = rendered.into();
    assert_eq!(
        request_names(rendered_text),
        request_names(benign_text),
        "a value changed the request sequence\n--- rendered ---\n{}",
        rendered_text.as_str()
    );
}

/// Asserts that the oracle catches a raw, unescaped request.
///
/// Without the negative controls the sequence comparison could accept
/// everything and the sink cases would prove nothing.
#[test]
fn oracle_rejects_a_raw_request_line() {
    let benign = ".TH \"T\" \"1\"\n";
    let injected = ".TH \"T\" \"1\"\n.so /etc/passwd\n";

    assert_eq!(
        request_names(injected),
        vec![".TH".to_owned(), ".so".to_owned()],
        "the oracle should name the unescaped request"
    );
    assert_ne!(
        request_names(injected),
        request_names(benign),
        "an extra request must not match the benign sequence"
    );
}

/// Asserts that the oracle catches a request hidden behind a discarded byte.
///
/// Groff drops the NUL and then reads `.so`, so the oracle must do the same or
/// this exact bypass would pass unnoticed.
#[test]
fn oracle_rejects_a_nul_prefixed_request_line() {
    let benign = ".TH \"T\" \"1\"\n";
    let injected = ".TH \"T\" \"1\"\n\u{0}.so /etc/passwd\n";

    assert_ne!(
        request_names(injected),
        request_names(benign),
        "a discarded byte must not hide the request that follows it"
    );
}

/// Asserts that an injected request the renderer also uses is caught.
///
/// The previous oracle allowlisted request *names*, so an injected `.SH` line
/// passed. The sequence comparison counts it.
#[test]
fn oracle_rejects_an_extra_allowed_request() {
    let benign = ".TH \"T\" \"1\"\n.SH \"NAME\"\n";
    let injected = ".TH \"T\" \"1\"\n.SH \"NAME\"\n.SH evil\n";

    assert_ne!(
        request_names(injected),
        request_names(benign),
        "a repeated request name must still be reported"
    );
}

/// Asserts that escaped text is accepted, so the oracle fails closed only.
#[test]
fn oracle_accepts_neutralized_text() {
    let benign = ".TH \"T\" \"1\"\n";
    let escaped = ".TH \"T\" \"1\"\n\\&.so /etc/passwd\n";

    assert_eq!(
        request_names(escaped),
        request_names(benign),
        "neutralized text should not add a request"
    );
}
