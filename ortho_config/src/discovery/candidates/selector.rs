//! Configuration-path selector classification and candidate construction.
//!
//! A non-empty selector value names an explicit, required path. Relative values
//! are anchored to the environment source's working directory; when the source
//! cannot report one, selection fails closed with a required error rather than
//! falling back to the process directory.

use std::path::PathBuf;
use std::sync::Arc;

use crate::OrthoError;

use super::super::ConfigDiscovery;
use super::super::candidate_set::{AssemblyFailure, CandidateAccumulator, CandidatePolicy};
use super::super::telemetry;
use super::anchor::AnchorFailure;

/// A configured selector's value, classified.
enum SelectorValue {
    /// The variable is configured but unset in the environment.
    Unset,
    /// The variable is set to an empty value, which discovery ignores.
    Empty,
    /// The variable names a path, preserved as read.
    Accepted(std::ffi::OsString),
}

impl ConfigDiscovery {
    /// Push the configuration-path selector, reporting how it resolved.
    ///
    /// Owns the not-configured case, the accumulator side effect, and the
    /// required error for a relative value that cannot be anchored. The value
    /// classification lives in [`ConfigDiscovery::classify_selector`] so the
    /// three-way rule can be read (and changed) in one place.
    ///
    /// A relative selector is resolved against the environment source's
    /// working directory, never the process's. When the source cannot report
    /// one, the path cannot be read without bypassing that boundary, so
    /// selection fails closed with a required error instead of dropping the
    /// selector and letting automatic discovery decide.
    pub(super) fn push_selector(
        &self,
        acc: &mut CandidateAccumulator,
    ) -> (&'static str, Option<AssemblyFailure>) {
        let Some(env_var) = self.env_var.as_ref() else {
            return (telemetry::SELECTOR_NOT_CONFIGURED, None);
        };
        // An empty selector value selects nothing, so it must not be handed to
        // the accumulator: that would classify it as a required path and fail
        // closed, which is the opposite of the documented non-selection rule.
        match self.classify_selector(env_var) {
            SelectorValue::Unset => (telemetry::SELECTOR_UNSET, None),
            SelectorValue::Empty => (telemetry::SELECTOR_EMPTY, None),
            SelectorValue::Accepted(value) => {
                let raw = PathBuf::from(value);
                let path = match self.anchor(raw.clone()) {
                    Ok(path) => path,
                    Err(failure) => {
                        return (
                            telemetry::SELECTOR_DROPPED,
                            Some(AssemblyFailure {
                                source: telemetry::CANDIDATE_SELECTOR,
                                error: selector_anchor_error(raw, failure),
                            }),
                        );
                    }
                };
                // A non-empty selector is explicit, so its path is required even
                // though unset and empty values reach no arm here. An accepted
                // value is non-empty by classification, so the accumulator
                // cannot record an empty-path failure for it; anything it does
                // record stays on the accumulator and reaches the caller
                // through the assembled set, so no failure is dropped here.
                let _ = acc.push(
                    path,
                    telemetry::CANDIDATE_SELECTOR,
                    CandidatePolicy::Required,
                );
                (telemetry::SELECTOR_ACCEPTED, None)
            }
        }
    }

    /// Classify the configured selector's lookup result.
    ///
    /// The three non-accepting states are kept distinct because they call for
    /// different action: no selector was configured at all (handled by the
    /// caller), one was configured but the operator has not set it, or it is
    /// set to an empty value — the last being a likely mistake that discovery
    /// deliberately ignores. An accepted value keeps its `OsString` so the
    /// caller can convert it to a path without a lossy round trip.
    fn classify_selector(&self, env_var: &str) -> SelectorValue {
        match self.env_source.get(env_var) {
            None => SelectorValue::Unset,
            Some(value) if value.is_empty() => SelectorValue::Empty,
            Some(value) => SelectorValue::Accepted(value),
        }
    }
}

/// Builds the required error for a selector the source could not anchor.
///
/// Three different reasons reach this call, and the caller needs to know
/// which: a source with no working directory, a Windows drive-relative value
/// that no single source directory could anchor, or a drive-less directory
/// that cannot give a rooted value a prefix.
fn selector_anchor_error(raw: PathBuf, failure: AnchorFailure) -> Arc<OrthoError> {
    match failure {
        AnchorFailure::DriveRelative => drive_relative_selector_error(raw),
        AnchorFailure::NoDirectory => unanchored_selector_error(raw),
        AnchorFailure::DirectoryWithoutPrefix => prefixless_selector_error(raw),
    }
}

/// Builds the required error for a Windows drive-relative selector.
///
/// `C:chosen.toml` has a drive prefix but no root, so Windows resolves it
/// against that drive's process working directory — not the directory the
/// source reports, and not any directory the source *could* report, because it
/// speaks about one working directory rather than one per drive. This is a
/// different failure from "the source has no working directory", and saying so
/// keeps the diagnostic actionable.
fn drive_relative_selector_error(path: PathBuf) -> Arc<OrthoError> {
    Arc::new(OrthoError::File {
        path,
        source: Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            concat!(
                "configuration path selector is drive-relative; Windows resolves ",
                "it against that drive's process working directory, which an ",
                "injected environment source cannot supply"
            ),
        )),
    })
}

/// Builds the required error for a rooted selector whose source has no prefix.
///
/// The source reported a directory, but a drive-less one such as `\workspace`.
/// Joining `\chosen.toml` to it keeps the value drive-less, so Windows would
/// still resolve it on the process's current drive. Saying the source "cannot
/// report a working directory" would be false; the directory is the problem.
fn prefixless_selector_error(path: PathBuf) -> Arc<OrthoError> {
    Arc::new(OrthoError::File {
        path,
        source: Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            concat!(
                "configuration path selector is rooted but the environment ",
                "source's working directory has no drive or share prefix, so ",
                "the path cannot be anchored deterministically"
            ),
        )),
    })
}

/// Builds the required error for a relative selector that cannot be anchored.
///
/// A relative selector must resolve against the environment source's working
/// directory. When the source cannot report one, reading the path would fall
/// back to the process's working directory, which is exactly what the injected
/// source boundary prevents. Selection therefore fails closed instead of
/// dropping the selector and letting automatic discovery choose a different
/// file.
fn unanchored_selector_error(path: PathBuf) -> Arc<OrthoError> {
    Arc::new(OrthoError::File {
        path,
        source: Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            concat!(
                "configuration path selector is relative but the environment ",
                "source cannot report a working directory"
            ),
        )),
    })
}
