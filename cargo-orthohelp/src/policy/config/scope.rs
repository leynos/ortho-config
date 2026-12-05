//! Exception matching shared by every policy consumer.
//!
//! A configured exception says one item is allowed to depart from policy, and
//! optionally on which command path. Both the skill-manifest validator and the
//! agent-context rule groups must answer "does this exception cover this
//! finding?" identically, or the two consumers disagree about a project that
//! changed nothing. This module is therefore the only implementation of that
//! question: each consumer converts its exception to [`ExceptionScope`] and
//! calls [`ExceptionScope::covers`].
//!
//! The type borrows rather than copies, so matching a report's findings costs
//! no allocation beyond joining a command path. Joining happens here, and only
//! for a scoped exception: an unscoped exception covers every path without
//! rendering one.

use ortho_config::agent_context::PolicyException as WireException;

use crate::policy::config::{ExceptionKind, PolicyException};

/// Borrowed view of one exception, shared by every rule group and validator.
///
/// # Examples
///
/// ```rust
/// use cargo_orthohelp::policy::config::{ExceptionKind, PolicyException};
/// use cargo_orthohelp::policy::ExceptionScope;
///
/// let exception = PolicyException {
///     kind: ExceptionKind::Flag,
///     name: "--no-emoji".to_owned(),
///     reason: "legacy spelling kept for one release".to_owned(),
///     command_path: Some("demo render".to_owned()),
/// };
/// let scope = ExceptionScope::from(&exception);
///
/// assert!(scope.covers(ExceptionKind::Flag, "no-emoji", &["demo".to_owned(), "render".to_owned()]));
/// assert!(!scope.covers(ExceptionKind::Flag, "no-emoji", &["demo".to_owned()]));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExceptionScope<'a> {
    /// Whether the exception names a verb or a flag.
    pub kind: ExceptionKind,
    /// Exception name, written the way it appears on the command line.
    pub name: &'a str,
    /// Optional command path the exception is scoped to.
    pub command_path: Option<&'a str>,
}

impl<'a> ExceptionScope<'a> {
    /// Returns whether this exception excuses `name` on `path`.
    ///
    /// The judged item's own `kind` must equal the exception's. Flag names
    /// compare after stripping every leading `-`, because both the exception
    /// table and agent context accept either spelling; verb names compare
    /// exactly. An exception with no `command_path` covers every path, and a
    /// scoped one covers only a path whose segments join with single spaces.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::config::{ExceptionKind, PolicyException};
    /// use cargo_orthohelp::policy::ExceptionScope;
    ///
    /// let exception = PolicyException {
    ///     kind: ExceptionKind::Flag,
    ///     name: "--json".to_owned(),
    ///     reason: "documented example".to_owned(),
    ///     command_path: None,
    /// };
    /// let scope = ExceptionScope::from(&exception);
    ///
    /// assert!(scope.covers(ExceptionKind::Flag, "--json", &["demo".to_owned()]));
    /// assert!(!scope.covers(ExceptionKind::Verb, "--json", &["demo".to_owned()]));
    /// ```
    #[must_use]
    pub fn covers(&self, kind: ExceptionKind, name: &str, path: &[String]) -> bool {
        self.kind == kind && names_match(kind, self.name, name) && self.covers_path(path)
    }

    /// Returns whether the exception's scope admits `path`.
    ///
    /// Rendering only happens for a scoped exception: an unscoped one covers
    /// every path, so the join is skipped.
    fn covers_path(&self, path: &[String]) -> bool {
        self.command_path
            .is_none_or(|scope| scope == path.join(" "))
    }

    /// Reads one exception from the agent-context wire form.
    ///
    /// The wire `kind` is a string so an older consumer tolerates a kind it
    /// does not know; this function applies the same rule and returns `None`
    /// for anything other than `verb` or `flag`. An unknown kind covers
    /// nothing.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::ExceptionScope;
    /// use ortho_config::agent_context::PolicyException;
    ///
    /// let known = PolicyException {
    ///     kind: "flag".to_owned(),
    ///     name: "--quiet".to_owned(),
    ///     command_path: None,
    /// };
    /// let unknown = PolicyException {
    ///     kind: "subcommand".to_owned(),
    ///     name: "--quiet".to_owned(),
    ///     command_path: None,
    /// };
    ///
    /// assert!(ExceptionScope::from_wire(&known).is_some());
    /// assert!(ExceptionScope::from_wire(&unknown).is_none());
    /// ```
    #[must_use]
    pub fn from_wire(exception: &'a WireException) -> Option<Self> {
        let kind = match exception.kind.as_str() {
            "verb" => ExceptionKind::Verb,
            "flag" => ExceptionKind::Flag,
            _ => return None,
        };
        Some(Self {
            kind,
            name: &exception.name,
            command_path: exception.command_path.as_deref(),
        })
    }
}

impl<'a> From<&'a PolicyException> for ExceptionScope<'a> {
    /// Views a configured exception, whose kind is already typed.
    fn from(exception: &'a PolicyException) -> Self {
        Self {
            kind: exception.kind,
            name: &exception.name,
            command_path: exception.command_path.as_deref(),
        }
    }
}

/// Returns whether an exception name matches the observed name.
///
/// Only a flag name tolerates dash prefixes, because only a flag is written
/// with them. A verb name that began with `-` would be malformed elsewhere, and
/// comparing it exactly here keeps the matcher from inventing an alias.
fn names_match(kind: ExceptionKind, exception_name: &str, observed: &str) -> bool {
    match kind {
        ExceptionKind::Flag => {
            exception_name.trim_start_matches('-') == observed.trim_start_matches('-')
        }
        ExceptionKind::Verb => exception_name == observed,
    }
}
