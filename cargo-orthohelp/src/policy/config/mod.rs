//! Policy configuration model and Cargo-metadata parsing.
//!
//! The configuration surface is `[package.metadata.ortho_config.policy]`:
//! one enforcement mode, an explicit exception list, and per-rule severity
//! levels under `rules`. The wire form [`PolicyConfigMetadata`] is
//! deserialized strictly from the metadata table (unknown keys are errors,
//! per Decision D7), then resolved into the domain [`PolicyConfig`] and the
//! paired [`PolicyInputs`] consumed by the policy evaluator and rule groups.
//! Resolution is consuming so a validated level map cannot be dropped by a
//! caller that only read the mode.
//!
//! [`scope`] holds the one exception matcher every rule group and validator
//! shares; nothing in this crate re-implements how an exception covers a
//! command.

use std::fmt;

use serde::{Deserialize, Serialize};

pub mod scope;

pub(crate) mod rule_levels;

pub use rule_levels::{RuleLevelError, RuleLevels};

use crate::policy::PolicyMode;

/// Resolved policy configuration for one evaluation.
///
/// The enforcement default is `PolicyMode::Off`, so running the check against
/// a package with no policy table checks nothing (Decision D9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyConfig {
    /// Enforcement mode in effect for the evaluation.
    pub mode: PolicyMode,
    /// Explicit project exceptions honouring the configuration.
    pub exceptions: Vec<PolicyException>,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            mode: PolicyMode::Off,
            exceptions: Vec::new(),
        }
    }
}

/// Wire form of `[package.metadata.ortho_config.policy]` as Cargo provides it.
///
/// Unknown keys inside the table are rejected so a misspelt option fails in
/// all modes instead of silently disabling policy (Decision D7). The `rules`
/// table is validated in full on deserialization, even for rules whose group
/// is not evaluated by the command, so a typo cannot silently disable a rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyConfigMetadata {
    /// Enforcement mode; defaults to `off` (opt-in).
    #[serde(default = "default_policy_mode")]
    pub mode: PolicyMode,
    /// Explicit project exceptions.
    #[serde(default)]
    pub exceptions: Vec<PolicyException>,
    /// Per-rule severity levels; an absent or empty table keeps every default.
    #[serde(default)]
    pub rules: RuleLevels,
}

impl Default for PolicyConfigMetadata {
    fn default() -> Self {
        Self {
            mode: PolicyMode::Off,
            exceptions: Vec::new(),
            rules: RuleLevels::default(),
        }
    }
}

impl PolicyConfigMetadata {
    /// Reads the optional policy table from a package's Cargo metadata value.
    ///
    /// `Cargo` exposes `package.metadata` as a JSON object; a missing
    /// `ortho_config` or `policy` key yields `None`, and a present table is
    /// deserialized strictly.
    ///
    /// # Errors
    ///
    /// Returns a `serde_json` error when the policy table exists but does not
    /// match the strict schema (for example an unknown key, an unknown rule
    /// identifier, or a missing `reason` on an exception).
    pub fn from_package_metadata(
        metadata: &serde_json::Value,
    ) -> Result<Option<Self>, serde_json::Error> {
        let Some(ortho_config) = metadata.get("ortho_config") else {
            return Ok(None);
        };
        let Some(policy) = ortho_config.get("policy") else {
            return Ok(None);
        };
        serde_json::from_value(policy.clone()).map(Some)
    }

    /// Consumes this metadata into the evaluator's configuration and inputs.
    ///
    /// The mode and exceptions become the domain [`PolicyConfig`]; the
    /// validated per-rule levels move into [`PolicyInputs`]. A caller that
    /// needs to override the mode must do so on the returned configuration
    /// only, leaving the levels untouched.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::config::PolicyConfigMetadata;
    /// use cargo_orthohelp::policy::PolicyMode;
    ///
    /// let metadata = PolicyConfigMetadata::default();
    /// let (config, inputs) = metadata.resolve();
    /// assert_eq!(config.mode, PolicyMode::Off);
    /// assert!(inputs.rule_levels().is_empty());
    /// ```
    #[must_use]
    pub fn resolve(self) -> (PolicyConfig, PolicyInputs) {
        let config = PolicyConfig {
            mode: self.mode,
            exceptions: self.exceptions,
        };
        let inputs = PolicyInputs::with_rule_levels(self.rules);
        (config, inputs)
    }

    /// Projects this metadata onto the configuration agent context advertises.
    ///
    /// Agent context records only the configured mode and exceptions. Per-rule
    /// levels and any transient report-mode override never reach it, and the
    /// borrowed projection avoids cloning the whole metadata table for
    /// callers that never evaluate rules.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::config::PolicyConfigMetadata;
    /// use cargo_orthohelp::policy::PolicyMode;
    ///
    /// let metadata = PolicyConfigMetadata::default();
    /// assert_eq!(metadata.advertisement().mode, PolicyMode::Off);
    /// ```
    #[must_use]
    pub fn advertisement(&self) -> PolicyConfig {
        PolicyConfig {
            mode: self.mode,
            exceptions: self.exceptions.clone(),
        }
    }
}

/// One explicit project exception from the policy table.
///
/// `reason` is mandatory so exceptions stay honest and reviewable; a missing
/// reason is a deserialization error. `command_path`, when present, scopes the
/// exception to one space-separated invocation path; otherwise the exception
/// is global (Decision D3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyException {
    /// Whether the exception names a verb or a flag.
    pub kind: ExceptionKind,
    /// Verb or flag name, written the way it appears on the command line.
    pub name: String,
    /// Why the project exempts this vocabulary item.
    pub reason: String,
    /// Optional command path the exception is scoped to.
    #[serde(default)]
    pub command_path: Option<String>,
}

/// Whether a policy exception names a verb or a flag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExceptionKind {
    /// A canonical command verb such as `get` or `list`.
    Verb,
    /// A canonical long flag such as `--json`.
    Flag,
}

impl fmt::Display for ExceptionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Verb => f.write_str("verb"),
            Self::Flag => f.write_str("flag"),
        }
    }
}

/// Inputs to a policy evaluation besides the configuration.
///
/// Configuration-scoped inputs travel here so `evaluate` and the rule groups
/// can share them without widening `PolicyConfig`. The struct is
/// `#[non_exhaustive]` and its storage is private: callers build it through
/// [`PolicyInputs::default`] or the checked constructors rather than a struct
/// literal.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PolicyInputs {
    /// Validated per-rule severity levels from the policy configuration.
    rule_levels: RuleLevels,
}

impl PolicyInputs {
    /// Builds inputs carrying validated per-rule severity levels.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::{PolicyInputs, PolicySeverity, RuleLevels};
    ///
    /// let levels = RuleLevels::try_new([(
    ///     "agent-native.output.json-missing",
    ///     PolicySeverity::Off,
    /// )])?;
    /// let inputs = PolicyInputs::with_rule_levels(levels);
    /// assert_eq!(
    ///     inputs
    ///         .rule_levels()
    ///         .level_for("agent-native.output.json-missing"),
    ///     Some(PolicySeverity::Off)
    /// );
    /// # Ok::<(), cargo_orthohelp::policy::RuleLevelError>(())
    /// ```
    #[must_use]
    pub const fn with_rule_levels(rule_levels: RuleLevels) -> Self {
        Self { rule_levels }
    }

    /// Borrows the validated per-rule severity levels.
    #[must_use]
    pub const fn rule_levels(&self) -> &RuleLevels {
        &self.rule_levels
    }
}

/// Keeps absent policy tables non-enforcing until a project opts into a mode.
const fn default_policy_mode() -> PolicyMode {
    PolicyMode::Off
}

#[cfg(test)]
mod rule_levels_tests;
#[cfg(test)]
mod rule_levels_toml_tests;
#[cfg(test)]
mod tests;
