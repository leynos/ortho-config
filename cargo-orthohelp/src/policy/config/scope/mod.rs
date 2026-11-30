//! The one exception matcher every rule group and validator shares.
//!
//! A project exempts a spelling from agent-native policy by naming it, and
//! optionally the command it applies to, in
//! `[package.metadata.ortho_config.policy].exceptions`. Three consumers need
//! that decision: the configuration sanity evaluator, the skill-manifest
//! validator, and each vocabulary rule group. Two implementations of "does
//! this exception cover this finding" would drift on exactly the scope and
//! dash-normalization cases that make an exception either work or silently do
//! nothing, so this module owns the only implementation.
//!
//! [`ExceptionScope`] is a borrowed view: it never allocates, so a rule group
//! can build one per finding without copying the configured strings. It also
//! reads the *wire* exception published in agent context, which carries a
//! string-typed `kind` rather than a domain [`ExceptionKind`]. An unknown kind
//! is deliberately inert: a consumer that does not recognize a future kind
//! ignores it rather than failing or over-matching.

use crate::policy::config::{ExceptionKind, PolicyException};

/// Borrowed view of one exception, shared by every rule group and validator.
///
/// The fields are public because a caller that already holds a
/// [`PolicyException`] may build the view directly; [`Self::from_wire`] is the
/// constructor for the agent-context wire form, which additionally decides
/// whether the kind is one this crate understands.
///
/// # Examples
///
/// ```
/// use cargo_orthohelp::policy::{ExceptionKind, ExceptionScope};
///
/// let scope = ExceptionScope {
///     kind: ExceptionKind::Verb,
///     name: "info",
///     command_path: Some("widgets info"),
/// };
/// let path = ["widgets".to_owned(), "info".to_owned()];
///
/// assert!(scope.covers(ExceptionKind::Verb, "info", &path));
/// assert!(!scope.covers(ExceptionKind::Verb, "info", &["widgets".to_owned()]));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExceptionScope<'a> {
    /// Whether the exception names a verb or a flag.
    pub kind: ExceptionKind,
    /// Verb or flag name, written the way it appears on the command line.
    pub name: &'a str,
    /// Command path the exception is scoped to, already space-joined.
    ///
    /// `None` means the exception is global.
    pub command_path: Option<&'a str>,
}

impl<'a> ExceptionScope<'a> {
    /// Returns whether this exception excuses `name` on `path`.
    ///
    /// The rules are the ones the skill validator has always applied, now
    /// stated once:
    ///
    /// - the exception's kind must equal `kind`, so a flag exception can never
    ///   silence a verb finding;
    /// - flag names compare after stripping every leading `-`, so `--format`,
    ///   `-format` and `format` are one spelling; verb names compare exactly,
    ///   because subcommand names are kebab-cased and punctuation is
    ///   meaningful there;
    /// - a `command_path` scope covers only the path whose segments, joined by
    ///   single spaces, equal it exactly; a path that merely starts with the
    ///   scope does not match. A scope of `None` covers every command.
    ///
    /// # Examples
    ///
    /// A flag exception matches its spelling regardless of dashes and ignores
    /// the path when it is global:
    ///
    /// ```
    /// use cargo_orthohelp::policy::{ExceptionKind, ExceptionScope};
    ///
    /// let scope = ExceptionScope {
    ///     kind: ExceptionKind::Flag,
    ///     name: "--format",
    ///     command_path: None,
    /// };
    /// let path = ["widgets".to_owned(), "export".to_owned()];
    ///
    /// assert!(scope.covers(ExceptionKind::Flag, "-format", &path));
    /// assert!(!scope.covers(ExceptionKind::Verb, "format", &path));
    /// ```
    #[must_use]
    pub fn covers(&self, kind: ExceptionKind, name: &str, path: &[String]) -> bool {
        self.kind == kind && names_match(self.kind, self.name, name) && self.covers_path(path)
    }

    /// Returns whether the scope extends to `path`.
    fn covers_path(&self, path: &[String]) -> bool {
        self.command_path
            .is_none_or(|scope| scope == path.join(" "))
    }

    /// Reads an agent-context wire exception.
    ///
    /// # Examples
    ///
    /// The wire kind is a string for forward tolerance, so an unrecognized
    /// kind yields `None` rather than an exception that matches anything:
    ///
    /// ```
    /// use ortho_config::agent_context::PolicyException;
    /// use cargo_orthohelp::policy::ExceptionScope;
    ///
    /// let verb = PolicyException {
    ///     kind: "verb".to_owned(),
    ///     name: "info".to_owned(),
    ///     command_path: None,
    /// };
    /// assert!(ExceptionScope::from_wire(&verb).is_some());
    ///
    /// let future = PolicyException {
    ///     kind: "positional".to_owned(),
    ///     ..verb
    /// };
    /// assert!(ExceptionScope::from_wire(&future).is_none());
    /// ```
    #[must_use]
    pub fn from_wire(exception: &'a ortho_config::agent_context::PolicyException) -> Option<Self> {
        Some(Self {
            kind: wire_kind(&exception.kind)?,
            name: &exception.name,
            command_path: exception.command_path.as_deref(),
        })
    }
}

impl<'a> From<&'a PolicyException> for ExceptionScope<'a> {
    fn from(exception: &'a PolicyException) -> Self {
        Self {
            kind: exception.kind,
            name: &exception.name,
            command_path: exception.command_path.as_deref(),
        }
    }
}

/// Returns whether an exception name matches the observed name.
fn names_match(kind: ExceptionKind, exception_name: &str, observed: &str) -> bool {
    match kind {
        ExceptionKind::Flag => {
            exception_name.trim_start_matches('-') == observed.trim_start_matches('-')
        }
        ExceptionKind::Verb => exception_name == observed,
    }
}

/// Maps an agent-context wire kind onto a domain exception kind.
///
/// The wire form is string-typed so a consumer never fails on a kind it does
/// not know; returning `None` keeps that tolerance without letting an unknown
/// kind cover findings.
fn wire_kind(kind: &str) -> Option<ExceptionKind> {
    match kind {
        "verb" => Some(ExceptionKind::Verb),
        "flag" => Some(ExceptionKind::Flag),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
