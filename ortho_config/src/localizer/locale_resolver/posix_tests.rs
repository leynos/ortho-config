//! Tests for POSIX locale interpretation.
//!
//! The text rules are checked two ways here. A bounded exhaustive enumeration
//! covers every sequence of up to five tokens from the alphabet that exposed
//! the review's faults, against the real parser, and a named table pins the
//! interpreter's documented values. `posix_property_tests` samples beyond the
//! enumeration with generated spellings and arbitrary text.

use super::posix::{interpret_posix_locale, is_portable};
use crate::{LanguageIdentifier, langid};
use rstest::rstest;

/// Tokens whose short sequences expose the interpreter's edge cases.
const TOKENS: [&str; 8] = ["C", "POSIX", "aa", "1", "_", ".", "@", " "];

/// Deepest token sequence the exhaustive enumeration reaches.
const MAX_TOKENS: usize = 5;

/// The portable locale every portable name means.
fn portable_locale() -> LanguageIdentifier {
    langid!("en-US")
}

/// The implementation the interpreter replaced, frozen as an oracle.
///
/// It mirrors the `hello_world` example's parser at the time of replacement:
/// trim, map the whole value `C` or `POSIX` to English, strip at the first
/// `.`, replace underscores, and parse.
fn example_parse(value: &str) -> Option<LanguageIdentifier> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "C" || trimmed == "POSIX" {
        return Some(portable_locale());
    }
    let without_encoding = trimmed.split('.').next()?;
    let normalized = without_encoding.replace('_', "-");
    normalized.parse().ok()
}

/// Every string of zero to five tokens from [`TOKENS`], in token order.
fn enumerated_strings() -> Vec<String> {
    let mut strings = vec![String::new()];
    let mut frontier = vec![String::new()];
    for _ in 0..MAX_TOKENS {
        let mut next = Vec::new();
        for prefix in &frontier {
            for token in TOKENS {
                let mut candidate = prefix.clone();
                candidate.push_str(token);
                strings.push(candidate.clone());
                next.push(candidate);
            }
        }
        frontier = next;
    }
    strings
}

/// Report whether the text contains only tag characters.
///
/// A rendered identifier never contains `_`, while text the old parser would
/// have received may. One predicate serves both so the module keeps a single
/// notion of the tag alphabet.
pub(super) fn is_tag_text(text: &str, allow_underscore: bool) -> bool {
    text.bytes().all(|byte| {
        byte.is_ascii_alphanumeric() || byte == b'-' || (allow_underscore && byte == b'_')
    })
}

/// Whether the frozen parser accepted an enumerated value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extension {
    /// The frozen parser rejected the value, so only the new rules decide.
    Rejected,
    /// The frozen parser accepted the value, so its meaning must be kept.
    Accepted,
}

/// One enumerated value and the base the interpreter derives from it.
struct Enumerated<'text> {
    /// The complete value, as an environment could hold it.
    value: &'text str,
    /// The language-and-territory base: trimmed, then cut at `.` or `@`.
    base: &'text str,
}

impl<'text> Enumerated<'text> {
    /// Derive the base the interpreter will use.
    fn new(value: &'text str) -> Self {
        let base = value.trim().split(['.', '@']).next().map_or("", str::trim);
        Self { value, base }
    }

    /// Interpret the value as the environment resolver does.
    fn interpret(&self) -> Option<LanguageIdentifier> {
        interpret_posix_locale(self.value)
    }

    /// Check INV-clean and the four INV-base spellings.
    ///
    /// The suffix, surrounding whitespace, and the separator spelling must
    /// never decide the answer, and no accepted value may render outside the
    /// tag alphabet.
    fn check_clean_and_base(&self, interpreted: Option<&LanguageIdentifier>) {
        if let Some(locale) = interpreted {
            let rendered = locale.to_string();
            assert!(
                is_tag_text(&rendered, false),
                "value {:?} produced non-tag output {rendered:?}",
                self.value
            );
        }
        assert_eq!(
            interpret_posix_locale(self.base).as_ref(),
            interpreted,
            "the codeset or modifier of {:?} changed the result",
            self.value
        );
        assert_eq!(
            interpret_posix_locale(self.value.trim()).as_ref(),
            interpreted,
            "surrounding whitespace in {:?} changed the result",
            self.value
        );
        assert_eq!(
            interpret_posix_locale(&self.value.replace('_', "-")).as_ref(),
            interpreted,
            "exchanging underscores for hyphens in {:?} changed the result",
            self.value
        );
        assert_eq!(
            interpret_posix_locale(&self.value.replace('-', "_")).as_ref(),
            interpreted,
            "exchanging hyphens for underscores in {:?} changed the result",
            self.value
        );
    }

    /// Apply INV-extension, returning whether the frozen parser accepted it.
    ///
    /// A value the old parser accepted without punctuation must keep its
    /// meaning; a POSIX base is the one deliberate correction.
    fn check_extension(&self, interpreted: Option<&LanguageIdentifier>) -> Extension {
        let Some(oracle) = example_parse(self.value) else {
            return Extension::Rejected;
        };
        let old_text = self.value.trim().split('.').next().unwrap_or_default();
        if self.base == "POSIX" {
            assert_eq!(
                interpreted,
                Some(&portable_locale()),
                "a POSIX base in {:?} must now mean en-US",
                self.value
            );
        } else if is_tag_text(old_text, true) {
            assert_eq!(
                interpreted,
                Some(&oracle),
                "the interpreter changed the meaning of {:?}",
                self.value
            );
        }
        Extension::Accepted
    }

    /// Report whether the base names the portable locale.
    fn is_portable_name(&self) -> bool {
        matches!(self.base, "C" | "POSIX")
    }

    /// Assert the portable rules, reporting one portable value found.
    fn count_portable(&self, interpreted: Option<&LanguageIdentifier>) -> usize {
        if !self.is_portable_name() {
            return 0;
        }
        assert_eq!(
            interpreted,
            Some(&portable_locale()),
            "the portable name in {:?} must mean en-US",
            self.value
        );
        assert!(
            is_portable(self.value),
            "the portable name in {:?} must be classified as portable",
            self.value
        );
        1
    }

    /// Count the frozen parser's acceptance and any newly accepted meaning.
    fn counts(&self, interpreted: Option<&LanguageIdentifier>) -> (usize, usize) {
        match self.check_extension(interpreted) {
            Extension::Accepted => (1, 0),
            Extension::Rejected if interpreted.is_some() => (0, 1),
            Extension::Rejected => (0, 0),
        }
    }
}

/// Check INV-base, INV-portable, INV-extension, and INV-clean exhaustively.
///
/// The enumeration is complete over the token alphabet, not over all strings;
/// the property tests below sample beyond it. Non-vacuity counters assert that
/// the oracle and the interpreter both accepted inputs, that the interpreter
/// newly accepted some, and that portable names occurred, so no assertion can
/// hold by never running.
#[test]
fn the_text_rules_hold_over_every_short_token_sequence() {
    let strings = enumerated_strings();
    assert_eq!(
        strings.len(),
        37_449,
        "the enumeration must cover every sequence of up to five tokens"
    );

    let mut example_accepted = 0;
    let mut newly_accepted = 0;
    let mut portable = 0;

    for value in &strings {
        let case = Enumerated::new(value);
        let interpreted = case.interpret();
        case.check_clean_and_base(interpreted.as_ref());
        portable += case.count_portable(interpreted.as_ref());
        let (accepted, newly) = case.counts(interpreted.as_ref());
        example_accepted += accepted;
        newly_accepted += newly;
    }

    // The planning run over the same alphabet found these counts. Pinning
    // them catches a rule change that quietly widens or narrows the domain.
    assert_eq!(example_accepted, 2_740, "the oracle's acceptance changed");
    assert_eq!(
        newly_accepted, 4_236,
        "the set of newly accepted values changed"
    );
    assert_eq!(portable, 3_078, "the set of portable values changed");
}

/// Named values cover every row of the decided table and the parser's quirks.
#[rstest]
#[case::portable_c("C", Some(langid!("en-US")))]
#[case::portable_c_codeset("C.UTF-8", Some(langid!("en-US")))]
#[case::portable_c_modifier("C@x", Some(langid!("en-US")))]
#[case::portable_posix("POSIX", Some(langid!("en-US")))]
#[case::portable_posix_codeset("POSIX.UTF-8", Some(langid!("en-US")))]
#[case::portable_posix_modifier("POSIX@x", Some(langid!("en-US")))]
#[case::bare_language("en", Some(langid!("en")))]
#[case::territory("ja_JP", Some(langid!("ja-JP")))]
#[case::codeset("ja_JP.UTF-8", Some(langid!("ja-JP")))]
#[case::modifier("de_DE@euro", Some(langid!("de-DE")))]
#[case::space_before_codeset("ja_JP .UTF-8", Some(langid!("ja-JP")))]
#[case::padded("  ja_JP  ", Some(langid!("ja-JP")))]
#[case::empty("", None)]
#[case::blank("   ", None)]
#[case::malformed_region("en_1@ab", None)]
#[case::parser_variant("en-1.ab", None)]
#[case::parser_sign("en-@abc", None)]
#[case::parser_space_variant("POSIX_1 aa", None)]
#[case::parser_punctuation_variant("en-1!ab", None)]
#[case::escape_sequence("en-\u{1b}[31m", None)]
#[case::real_word("english", Some(langid!("english")))]
#[case::undetermined("und", Some(langid!("und")))]
#[case::unset_word("unset", Some(langid!("unset")))]
fn named_values_are_interpreted(#[case] value: &str, #[case] expected: Option<LanguageIdentifier>) {
    assert_eq!(
        interpret_posix_locale(value),
        expected,
        "unexpected interpretation of {value:?}"
    );
}
