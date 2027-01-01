//! Policy report schema emitted by `cargo-orthohelp`.
//!
//! The report is a narrow machine-readable contract for agent-native warnings
//! and hard failures. It is owned by this tool until a later design decision
//! extracts a reusable report model into a lower crate.

use std::fmt;

use serde::{Deserialize, Serialize};

pub mod check;
pub mod config;
pub mod evaluate;
pub(crate) mod levels;
pub mod rules;
pub mod vocabulary;

pub use config::scope::ExceptionScope;
pub use config::{
    ExceptionKind, PolicyConfig, PolicyException, PolicyInputs, RuleLevelError, RuleLevels,
};
pub use evaluate::evaluate;

/// Current policy-report schema version.
pub const ORTHO_POLICY_REPORT_SCHEMA_VERSION: &str = "1";

/// Machine-readable policy report for one `cargo-orthohelp` run.
///
/// The `summary` field must reflect the severity counts in `results`. Both
/// fields are public and this type is cloneable, so directly mutating
/// `results` can break that invariant. Prefer [`PolicyReport::empty`] and
/// [`PolicyReport::with_results`] when constructing reports so the summary
/// stays synchronized with the result set.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PolicyReport {
    /// Policy-report schema version string.
    pub version: String,
    /// Tool that emitted the report.
    pub tool: String,
    /// Enforcement mode used by the run.
    pub mode: PolicyMode,
    /// Individual policy findings.
    pub results: Vec<PolicyResult>,
    /// Count summary grouped by severity.
    pub summary: PolicySummary,
    /// Explicit project exceptions honoured by the run.
    ///
    /// Schema-version-1 additive field (`#[serde(default)]`); the full
    /// exception shape including `reason` is published here, not in agent
    /// context (Decision D12).
    #[serde(default)]
    pub exceptions: Vec<config::PolicyException>,
    /// Canonical vocabulary the policy holds the project to.
    ///
    /// Schema-version-1 additive field (`#[serde(default)]`), populated from
    /// the [`vocabulary`] constants (Decision D14).
    #[serde(default)]
    pub vocabulary: Vocabulary,
}

impl PolicyReport {
    /// Creates an empty report for the supplied enforcement mode.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::{PolicyMode, PolicyReport};
    ///
    /// let report = PolicyReport::empty(PolicyMode::Warn);
    /// assert_eq!(report.tool, "cargo-orthohelp");
    /// assert!(report.results.is_empty());
    /// ```
    #[must_use]
    pub fn empty(mode: PolicyMode) -> Self {
        Self {
            version: ORTHO_POLICY_REPORT_SCHEMA_VERSION.to_owned(),
            tool: "cargo-orthohelp".to_owned(),
            mode,
            results: Vec::new(),
            summary: PolicySummary::default(),
            exceptions: Vec::new(),
            vocabulary: Vocabulary::default(),
        }
    }

    /// Creates a report and derives the summary from the supplied results.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::{PolicyMode, PolicyReport};
    ///
    /// let report = PolicyReport::with_results(PolicyMode::Warn, Vec::new());
    /// assert_eq!(report.summary.total, 0);
    /// ```
    #[must_use]
    pub fn with_results(mode: PolicyMode, results: Vec<PolicyResult>) -> Self {
        Self {
            summary: PolicySummary::from_results(&results),
            results,
            ..Self::empty(mode)
        }
    }

    /// Creates a report with findings, exceptions, and a vocabulary block.
    ///
    /// The summary is derived from `results`; `exceptions` and `vocabulary`
    /// are attached verbatim so the caller controls the advertised surface.
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::{PolicyMode, PolicyReport, Vocabulary};
    ///
    /// let report = PolicyReport::with_details(
    ///     PolicyMode::Warn,
    ///     Vec::new(),
    ///     Vec::new(),
    ///     Vocabulary::default(),
    /// );
    /// assert_eq!(report.mode, PolicyMode::Warn);
    /// assert!(report.vocabulary.verbs.is_empty());
    /// ```
    #[must_use]
    pub fn with_details(
        mode: PolicyMode,
        results: Vec<PolicyResult>,
        exceptions: Vec<config::PolicyException>,
        vocabulary: Vocabulary,
    ) -> Self {
        Self {
            summary: PolicySummary::from_results(&results),
            results,
            exceptions,
            vocabulary,
            ..Self::empty(mode)
        }
    }
}

/// Canonical vocabulary defaults advertised by a policy report.
///
/// Values mirror the [`vocabulary`] constants so a report
/// consumer can see exactly what the policy holds the project to without
/// importing the tool's internal list.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Vocabulary {
    /// Canonical command verbs, such as `get` and `list`.
    pub verbs: Vec<String>,
    /// Canonical long flags, written with the leading `--`.
    pub flags: Vec<String>,
}

/// Enforcement mode selected for policy evaluation.
///
/// `Default` is [`PolicyMode::Off`], matching the enforcement default: a
/// project that configures no policy is checked by nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyMode {
    /// Do not evaluate policy checks.
    #[default]
    Off,
    /// Emit findings without making them fatal.
    Warn,
    /// Treat deny-level findings as hard failures.
    Deny,
}

impl fmt::Display for PolicyMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Off => f.write_str("off"),
            Self::Warn => f.write_str("warn"),
            Self::Deny => f.write_str("deny"),
        }
    }
}

/// One policy finding.
///
/// The type is `#[non_exhaustive]` so a later field is an additive change for
/// every consumer; build one with [`PolicyResult::new`] and the `with_*`
/// builders rather than a struct literal.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[non_exhaustive]
pub struct PolicyResult {
    /// Stable policy rule identifier.
    pub rule_id: String,
    /// Machine-readable finding code.
    pub code: String,
    /// Finding severity.
    pub severity: PolicySeverity,
    /// Human-readable diagnostic message.
    pub message: String,
    /// Optional source location.
    #[serde(default)]
    pub location: Option<SourceLocation>,
    /// Canonical usage that would satisfy the rule.
    ///
    /// The first whitespace-delimited token is the canonical spelling; any
    /// remainder describes the value it should carry. That definition is the
    /// same for every rule group, so a consumer can read the field without
    /// knowing which group produced the finding. `None` means the rule has no
    /// single canonical replacement to name.
    ///
    /// Additive schema-version-1 field: a report written before it existed
    /// deserializes with `None`, and a `None` replacement is not serialized.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replacement: Option<String>,
}

impl PolicyResult {
    /// Creates a finding with no source location and no replacement.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::{PolicyResult, PolicySeverity};
    ///
    /// let finding = PolicyResult::new(
    ///     "agent-native.example",
    ///     "example_code",
    ///     PolicySeverity::Warn,
    ///     "an example finding",
    /// );
    /// assert!(finding.location.is_none());
    /// assert!(finding.replacement.is_none());
    /// ```
    #[must_use]
    pub fn new(
        rule_id: impl Into<String>,
        code: impl Into<String>,
        severity: PolicySeverity,
        message: impl Into<String>,
    ) -> Self {
        Self {
            rule_id: rule_id.into(),
            code: code.into(),
            severity,
            message: message.into(),
            location: None,
            replacement: None,
        }
    }

    /// Attaches the canonical usage this finding recommends.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::{PolicyResult, PolicySeverity};
    ///
    /// let finding = PolicyResult::new("rule", "code", PolicySeverity::Deny, "message")
    ///     .with_replacement("get");
    /// assert_eq!(finding.replacement.as_deref(), Some("get"));
    /// ```
    #[must_use]
    pub fn with_replacement(self, replacement: impl Into<String>) -> Self {
        Self {
            replacement: Some(replacement.into()),
            ..self
        }
    }

    /// Attaches a source location.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::{PolicyResult, PolicySeverity, SourceLocation};
    ///
    /// let finding = PolicyResult::new("rule", "code", PolicySeverity::Deny, "message")
    ///     .with_location(SourceLocation {
    ///         file: "Cargo.toml".to_owned(),
    ///         range: None,
    ///     });
    /// assert_eq!(
    ///     finding.location.as_ref().map(|location| location.file.as_str()),
    ///     Some("Cargo.toml")
    /// );
    /// ```
    #[must_use]
    pub fn with_location(self, location: SourceLocation) -> Self {
        Self {
            location: Some(location),
            ..self
        }
    }
}

/// Severity of one policy finding.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PolicySeverity {
    /// Suppressed or informational result.
    Off,
    /// Non-fatal policy warning.
    Warn,
    /// Hard policy failure.
    Deny,
}

/// Optional source location for a policy result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceLocation {
    /// Repository-relative or package-relative file path.
    pub file: String,
    /// Optional start and end range.
    #[serde(default)]
    pub range: Option<SourceRange>,
}

/// One-based source range.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceRange {
    /// Start position.
    pub start: SourcePosition,
    /// End position.
    pub end: SourcePosition,
}

/// One-based source position.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourcePosition {
    /// One-based line number.
    pub line: u32,
    /// One-based column number.
    pub column: u32,
}

/// Count summary grouped by policy severity.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PolicySummary {
    /// Number of off-level results.
    pub off: usize,
    /// Number of warning results.
    pub warn: usize,
    /// Number of deny results.
    pub deny: usize,
    /// Total number of results.
    pub total: usize,
}

impl PolicySummary {
    /// Builds a summary from policy results.
    #[must_use]
    pub fn from_results(results: &[PolicyResult]) -> Self {
        let mut summary = Self::default();
        for result in results {
            match result.severity {
                PolicySeverity::Off => summary.off += 1,
                PolicySeverity::Warn => summary.warn += 1,
                PolicySeverity::Deny => summary.deny += 1,
            }
        }
        summary.total = results.len();
        summary
    }
}

#[cfg(test)]
mod tests;
