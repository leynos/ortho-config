//! Serde-free domain vocabulary for policy rules and severity levels.
//!
//! This module owns the one list of accepted stable rule identifiers, the
//! validated [`RuleLevels`] map, the evaluator inputs that carry it, and the
//! single helper every rule group uses to apply configured levels. Keeping it
//! free of serde and Cargo-metadata concerns lets rule evaluators depend on
//! domain vocabulary rather than the wire adapter in [`super::config`].
//!
//! The rule list is private to the crate; downstream callers reach levels
//! through [`RuleLevels`] and [`PolicyInputs`], re-exported from
//! `policy::config` and the `policy` root for path stability.

use std::collections::BTreeMap;
use std::fmt;

use crate::policy::{PolicyMode, PolicyResult, PolicySeverity};

/// Stable policy rule identifier for a malformed exception.
pub(crate) const CONFIG_MALFORMED_EXCEPTION: &str = "agent-native.config.malformed-exception";
/// Stable policy rule identifier for a redundant exception.
pub(crate) const CONFIG_REDUNDANT_EXCEPTION: &str = "agent-native.config.redundant-exception";
/// Stable policy rule identifier for a duplicate exception.
pub(crate) const CONFIG_DUPLICATE_EXCEPTION: &str = "agent-native.config.duplicate-exception";
/// Stable policy rule identifier for a destructive command without a bypass.
pub(crate) const BEHAVIOUR_DESTRUCTIVE_BYPASS: &str = "agent-native.behaviour.destructive-bypass";
/// Stable policy rule identifier for an interactive command without a bypass.
pub(crate) const BEHAVIOUR_PROMPT_BYPASS: &str = "agent-native.behaviour.prompt-bypass";
/// Stable policy rule identifier for a bypass naming no declared input.
pub(crate) const BEHAVIOUR_BYPASS_UNKNOWN: &str = "agent-native.behaviour.bypass-unknown";
/// Stable policy rule identifier for omitted behaviour metadata.
pub(crate) const BEHAVIOUR_UNDECLARED: &str = "agent-native.behaviour.undeclared";
/// Stable policy rule identifier for a data command without JSON support.
pub(crate) const OUTPUT_JSON_MISSING: &str = "agent-native.output.json-missing";
/// Stable policy rule identifier for an off-policy command verb.
pub(crate) const VOCABULARY_NONCANONICAL_VERB: &str = "agent-native.vocabulary.noncanonical-verb";
/// Stable policy rule identifier for an off-policy flag spelling.
pub(crate) const VOCABULARY_NONCANONICAL_FLAG: &str = "agent-native.vocabulary.noncanonical-flag";
/// Stable policy rule identifier for a legacy or improvised glossary spelling.
pub(crate) const GLOBAL_OPTIONS_NEAR_MISS: &str = "agent-native.global-options.near-miss";
/// Stable policy rule identifier for a boolean policy option.
pub(crate) const GLOBAL_OPTIONS_VALUE: &str = "agent-native.global-options.value";

/// Every accepted stable rule identifier, in reporting-group order.
pub(crate) const RULE_IDS: [&str; 12] = [
    CONFIG_MALFORMED_EXCEPTION,
    CONFIG_REDUNDANT_EXCEPTION,
    CONFIG_DUPLICATE_EXCEPTION,
    BEHAVIOUR_DESTRUCTIVE_BYPASS,
    BEHAVIOUR_PROMPT_BYPASS,
    BEHAVIOUR_BYPASS_UNKNOWN,
    BEHAVIOUR_UNDECLARED,
    OUTPUT_JSON_MISSING,
    VOCABULARY_NONCANONICAL_VERB,
    VOCABULARY_NONCANONICAL_FLAG,
    GLOBAL_OPTIONS_NEAR_MISS,
    GLOBAL_OPTIONS_VALUE,
];

/// Returns the canonical constant for an exact accepted rule identifier.
pub(crate) fn canonical_rule_id(rule_id: &str) -> Option<&'static str> {
    RULE_IDS.into_iter().find(|canonical| *canonical == rule_id)
}

/// Validated map from stable rule identifier to configured severity level.
///
/// Missing and empty tables denote the empty map. An instance can only be
/// built from known identifiers and valid levels, through deserialization or
/// [`RuleLevels::try_new`], so an evaluator probing [`RuleLevels::level_for`]
/// never has to interpret an invalid key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleLevels {
    /// Rules with a configured level; rules absent from the map keep their
    /// rule-group default.
    levels: BTreeMap<&'static str, PolicySeverity>,
}

impl RuleLevels {
    /// Builds a validated map from rule-identifier and level pairs.
    ///
    /// Duplicate identifiers resolve to the later pair.
    ///
    /// # Errors
    ///
    /// Returns [`RuleLevelError`] when any identifier is not an accepted
    /// stable rule identifier.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use cargo_orthohelp::policy::{PolicySeverity, RuleLevels};
    ///
    /// let levels = RuleLevels::try_new([(
    ///     "agent-native.config.redundant-exception",
    ///     PolicySeverity::Deny,
    /// )])?;
    /// assert_eq!(
    ///     levels.level_for("agent-native.config.redundant-exception"),
    ///     Some(PolicySeverity::Deny)
    /// );
    /// # Ok::<(), cargo_orthohelp::policy::RuleLevelError>(())
    /// ```
    pub fn try_new<I, K>(entries: I) -> Result<Self, RuleLevelError>
    where
        I: IntoIterator<Item = (K, PolicySeverity)>,
        K: AsRef<str>,
    {
        let mut levels = BTreeMap::new();
        for (rule_id, severity) in entries {
            let canonical = canonical_rule_id(rule_id.as_ref()).ok_or(RuleLevelError)?;
            levels.insert(canonical, severity);
        }
        Ok(Self { levels })
    }

    /// Returns whether no rule has a configured level.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    /// Returns the configured level for one exact rule identifier.
    ///
    /// `None` means the rule keeps its default level. A level of
    /// [`PolicySeverity::Off`] is a configured suppression, distinguishable
    /// from absence.
    #[must_use]
    pub fn level_for(&self, rule_id: &str) -> Option<PolicySeverity> {
        self.levels.get(rule_id).copied()
    }

    /// Returns the number of rules with a configured level.
    #[must_use]
    pub fn len(&self) -> usize {
        self.levels.len()
    }

    /// Iterates over configured rule identifiers and levels in ascending
    /// identifier order.
    #[must_use = "iterators should be consumed to inspect rule levels"]
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, PolicySeverity)> + '_ {
        self.levels
            .iter()
            .map(|(rule_id, level)| (*rule_id, *level))
    }
}

/// Applies configured per-rule levels to eligible evaluation rows.
///
/// This is the single policy helper every evaluator routes its rows through
/// before building the report. A configured `off` level drops the row, a
/// configured `warn` or `deny` level substitutes the row's severity, and a
/// rule with no configured level keeps whatever default the evaluator chose.
/// Row order and every field other than severity are preserved.
pub(crate) fn apply_rule_levels(
    mode: PolicyMode,
    results: Vec<PolicyResult>,
    inputs: &PolicyInputs,
) -> Vec<PolicyResult> {
    if mode == PolicyMode::Off {
        return Vec::new();
    }
    results
        .into_iter()
        .filter_map(
            |result| match inputs.rule_levels().level_for(result.rule_id.as_str()) {
                None => Some(result),
                Some(PolicySeverity::Off) => None,
                Some(level) => Some(PolicyResult {
                    severity: level,
                    ..result
                }),
            },
        )
        .collect()
}

/// Error returned when a [`RuleLevels`] map cannot be built.
///
/// The message names the error category only: it never echoes a caller's
/// raw identifier or value, in `Display` or `Debug`, so a mistyped secret
/// cannot leak into a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleLevelError;

impl fmt::Display for RuleLevelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("unknown policy rule identifier")
    }
}

impl std::error::Error for RuleLevelError {}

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
