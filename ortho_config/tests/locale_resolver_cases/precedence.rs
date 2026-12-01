//! Exhaustive precedence coverage for environment-backed locale resolution.
//!
//! POSIX fixes the order `LC_ALL`, `LC_MESSAGES`, `LANG` and says an unusable
//! value does not decide. Eight class representatives per variable give 512
//! states, small enough to enumerate completely. The oracle folds over class
//! labels and never reads the strings, and every state records the lookups, so
//! the winner is identified even where two classes produce the same locale.

use ortho_config::{EnvLocaleResolver, EnvSource, LocaleResolver, MapEnv, langid};
use pretty_assertions::assert_eq;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Variables consulted, in POSIX precedence order.
const VARIABLES: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];

/// One representative behaviour an environment value can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    /// The variable is unset.
    Unset,
    /// The variable holds the empty string.
    Empty,
    /// The variable holds only whitespace.
    Blank,
    /// The variable holds a value that is not valid Unicode.
    NonUnicode,
    /// The variable holds text that names no locale.
    Unrecognized,
    /// The variable holds a portable locale name.
    Portable,
    /// The variable holds a portable locale name with a codeset suffix.
    PortableWithCodeset,
    /// The variable holds a language tag.
    Usable,
}

/// Every representative class, in a fixed order.
const CLASSES: [Class; 8] = [
    Class::Unset,
    Class::Empty,
    Class::Blank,
    Class::NonUnicode,
    Class::Unrecognized,
    Class::Portable,
    Class::PortableWithCodeset,
    Class::Usable,
];

/// Index the oracle reports when no variable decides.
const FALLBACK_WINNER: usize = VARIABLES.len();

/// The distinct language tag the usable class uses for one variable.
///
/// A distinct tag per variable lets the recorded lookup sequence identify the
/// winner even when the portable and fallback answers both equal `en-US`.
const fn usable_tag(variable_index: usize) -> ortho_config::LanguageIdentifier {
    match variable_index {
        0 => langid!("ja-JP"),
        1 => langid!("de-DE"),
        _ => langid!("fr-FR"),
    }
}

/// Build the representative value for one class at one variable.
fn value_for(class: Class, variable_index: usize) -> Option<OsString> {
    match class {
        Class::Unset => None,
        Class::Empty => Some(OsString::new()),
        Class::Blank => Some(OsString::from("   ")),
        Class::NonUnicode => Some(super::non_unicode_value()),
        Class::Unrecognized => Some(OsString::from("12345")),
        Class::Portable => Some(OsString::from("C")),
        Class::PortableWithCodeset => Some(OsString::from("C.UTF-8")),
        Class::Usable => Some(OsString::from(usable_tag(variable_index).to_string())),
    }
}

/// The oracle: which locale wins, and which variable decided.
///
/// The answer depends only on the classes, never on the strings they stand
/// for, so a bug in the interpreter cannot move the oracle with it.
fn expected(classes: [Class; 3]) -> (ortho_config::LanguageIdentifier, usize) {
    for (variable_index, class) in classes.into_iter().enumerate() {
        match class {
            Class::Usable => return (usable_tag(variable_index), variable_index),
            Class::Portable | Class::PortableWithCodeset => {
                return (langid!("en-US"), variable_index);
            }
            Class::Unset
            | Class::Empty
            | Class::Blank
            | Class::NonUnicode
            | Class::Unrecognized => {}
        }
    }
    (langid!("en-US"), FALLBACK_WINNER)
}

/// An environment source that records every variable name it is asked for.
struct RecordingEnv {
    /// The fixed values the source answers with.
    inner: MapEnv,
    /// Looked-up names, in order.
    lookups: Mutex<Vec<String>>,
}

impl RecordingEnv {
    /// Wrap a fixed source and start an empty lookup log.
    const fn new(inner: MapEnv) -> Self {
        Self {
            inner,
            lookups: Mutex::new(Vec::new()),
        }
    }

    /// Return a copy of the lookups observed so far.
    fn lookups(&self) -> Vec<String> {
        lock(&self.lookups).clone()
    }
}

impl fmt::Debug for RecordingEnv {
    /// Print the wrapped source's shape but not the recorded names.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RecordingEnv")
            .field("inner", &self.inner)
            .finish_non_exhaustive()
    }
}

impl EnvSource for RecordingEnv {
    /// Record the exact name requested, then answer from the fixed source.
    fn get(&self, key: &str) -> Option<OsString> {
        lock(&self.lookups).push(key.to_owned());
        self.inner.get(key)
    }
}

/// Lock a lookup log, recovering from a poisoned mutex.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Arrange one state's values, resolve its boot locale, and record the lookups.
fn resolve_state(classes: [Class; 3]) -> (ortho_config::LanguageIdentifier, Vec<String>) {
    let mut values = MapEnv::new();
    for (variable_index, class) in classes.into_iter().enumerate() {
        let Some(value) = value_for(class, variable_index) else {
            continue;
        };
        let Some(variable) = VARIABLES.get(variable_index) else {
            continue;
        };
        values.insert(*variable, value);
    }
    let recording = Arc::new(RecordingEnv::new(values));
    let resolver = EnvLocaleResolver::new(recording.clone());
    super::capture::allow_events(|| {
        let locale = resolver.boot_locale();
        (locale, recording.lookups())
    })
}

/// Every class combination resolves to the first usable variable, or `en-US`.
///
/// The complete 512-state space runs, and each variable plus the fallback wins
/// at least once, so no assertion can hold because its case never occurred.
#[test]
fn every_class_combination_resolves_by_posix_order() {
    let mut states = 0;
    let mut winners = BTreeSet::new();

    for first in CLASSES {
        for second in CLASSES {
            for third in CLASSES {
                states += 1;
                let classes = [first, second, third];
                let (expected_locale, winner) = expected(classes);

                let (actual, lookups) = resolve_state(classes);
                assert_eq!(
                    actual, expected_locale,
                    "state {classes:?} resolved to {actual}"
                );

                let expected_lookups = VARIABLES
                    .iter()
                    .take(winner + 1)
                    .map(|variable| (*variable).to_owned())
                    .collect::<Vec<_>>();
                assert_eq!(
                    lookups, expected_lookups,
                    "state {classes:?} consulted the wrong variables"
                );
                winners.insert(winner);
            }
        }
    }

    assert_eq!(states, 512, "every class combination must run");
    for winner in 0..=FALLBACK_WINNER {
        assert!(
            winners.contains(&winner),
            "winner index {winner} never occurred, so its cases prove nothing"
        );
    }
}

/// An environment whose single looked-up value can change between calls.
struct MutableEnv {
    /// The current value of `LANG`; every other name is unset.
    value: Mutex<Option<OsString>>,
}

impl MutableEnv {
    /// Start with `LANG` set to `value`.
    fn new(value: &str) -> Self {
        Self {
            value: Mutex::new(Some(OsString::from(value))),
        }
    }

    /// Replace `LANG`'s value for subsequent lookups.
    fn set(&self, value: &str) {
        *lock(&self.value) = Some(OsString::from(value));
    }
}

impl fmt::Debug for MutableEnv {
    /// Print the source's shape, never its value.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MutableEnv").finish_non_exhaustive()
    }
}

impl EnvSource for MutableEnv {
    /// Answer `LANG` from the mutable cell and every other name as unset.
    fn get(&self, key: &str) -> Option<OsString> {
        if key == "LANG" {
            lock(&self.value).clone()
        } else {
            None
        }
    }
}

/// A later call observes a changed environment: the resolver holds no snapshot.
///
/// The negative control for this test is a resolver that caches its answer at
/// construction; it fails the second assertion.
#[test]
fn a_changed_source_is_observed_by_the_next_call() {
    let env = Arc::new(MutableEnv::new("ja-JP"));
    let resolver = EnvLocaleResolver::new(env.clone());

    let first = super::capture::allow_events(|| resolver.boot_locale());
    assert_eq!(
        first,
        langid!("ja-JP"),
        "the first call must read the current value"
    );

    env.set("de-DE");
    let second = super::capture::allow_events(|| resolver.boot_locale());
    assert_eq!(
        second,
        langid!("de-DE"),
        "a later call must read the source again, not a cached answer"
    );
}
