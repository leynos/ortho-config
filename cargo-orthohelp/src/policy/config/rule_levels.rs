//! Complete inventory of stable policy rule identifiers and per-rule levels.
//!
//! This module owns the one list of accepted rule identifiers and the type
//! that maps them to severity levels. Rule evaluators, the strict metadata
//! parser and the policy helper all read the same constants, so a new rule
//! can neither be configured under a name no evaluator emits nor emitted
//! under a name the parser rejects.
//!
//! The list is private to the crate; downstream callers reach levels through
//! [`RuleLevels`] and [`PolicyInputs`](super::PolicyInputs).

use std::collections::BTreeMap;
use std::fmt;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::policy::{PolicyInputs, PolicyMode, PolicyResult, PolicySeverity};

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

impl Serialize for RuleLevels {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(self.levels.len()))?;
        for (rule_id, level) in &self.levels {
            map.serialize_entry(rule_id, level)?;
        }
        map.end()
    }
}

/// Deserializes a strict rule-level table.
///
/// `serde`'s derived map deserializer would silently accept a non-string key
/// or duplicate identical keys; this visitor rejects every non-string key,
/// every key that is not an exact accepted identifier, every value that is
/// not an exact wire level, and any duplicate key. It also overrides the
/// scalar visitor methods so a wrong table shape never causes `serde`'s
/// default `invalid_type` message to echo the raw value. Every diagnostic is
/// a bounded category because raw values must not reach diagnostics.
impl<'de> Deserialize<'de> for RuleLevels {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_any(RuleLevelsVisitor)
    }
}

/// Visitor accepting only a map from exact rule identifiers to levels.
struct RuleLevelsVisitor;

impl RuleLevelsVisitor {
    /// Returns the single bounded diagnostic for a table of the wrong shape.
    /// The unexpected value is intentionally discarded.
    fn wrong_shape<E: serde::de::Error>() -> Result<RuleLevels, E> {
        Err(E::custom(
            "policy rules table must be a map from stable rule identifiers to severity levels",
        ))
    }

    /// Reads every entry of a rule-level map, rejecting duplicates.
    fn collect_levels<'de, A>(access: &mut A) -> Result<RuleLevels, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut levels = BTreeMap::new();
        while let Some(raw_key) = access.next_key::<serde_json::Value>()? {
            let canonical = parse_rule_key(&raw_key)?;
            let level = parse_rule_level(access)?;
            if levels.insert(canonical, level).is_some() {
                return Err(serde::de::Error::custom(
                    "policy rules table contains a duplicate rule identifier",
                ));
            }
        }
        Ok(RuleLevels { levels })
    }
}

impl<'de> Visitor<'de> for RuleLevelsVisitor {
    type Value = RuleLevels;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a map from stable rule identifiers to severity levels")
    }

    fn visit_seq<A>(self, _access: A) -> Result<Self::Value, A::Error>
    where
        A: serde::de::SeqAccess<'de>,
    {
        Self::wrong_shape()
    }

    fn visit_map<A>(self, mut access: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        Self::collect_levels(&mut access)
    }

    fn visit_bool<E: serde::de::Error>(self, _value: bool) -> Result<Self::Value, E> {
        Self::wrong_shape()
    }

    fn visit_i64<E: serde::de::Error>(self, _value: i64) -> Result<Self::Value, E> {
        Self::wrong_shape()
    }

    fn visit_u64<E: serde::de::Error>(self, _value: u64) -> Result<Self::Value, E> {
        Self::wrong_shape()
    }

    fn visit_f64<E: serde::de::Error>(self, _value: f64) -> Result<Self::Value, E> {
        Self::wrong_shape()
    }

    fn visit_str<E: serde::de::Error>(self, _value: &str) -> Result<Self::Value, E> {
        Self::wrong_shape()
    }

    fn visit_borrowed_str<E: serde::de::Error>(self, _value: &'de str) -> Result<Self::Value, E> {
        Self::wrong_shape()
    }

    fn visit_string<E: serde::de::Error>(self, _value: String) -> Result<Self::Value, E> {
        Self::wrong_shape()
    }

    fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
        Self::wrong_shape()
    }
}

/// Validates one JSON key as a string naming an accepted rule identifier.
fn parse_rule_key<E: serde::de::Error>(raw_key: &serde_json::Value) -> Result<&'static str, E> {
    let Some(key) = raw_key.as_str() else {
        return Err(E::custom(
            "policy rules table requires string rule identifiers",
        ));
    };
    canonical_rule_id(key)
        .ok_or_else(|| E::custom("policy rules table contains an unknown rule identifier"))
}

/// Reads one level value, replacing `serde`'s value-echoing error with a
/// bounded category message.
fn parse_rule_level<'de, A: MapAccess<'de>>(access: &mut A) -> Result<PolicySeverity, A::Error> {
    access.next_value().map_err(|_| {
        serde::de::Error::custom("policy rules table level must be \"off\", \"warn\" or \"deny\"")
    })
}

/// Returns the canonical constant for an exact accepted rule identifier.
fn canonical_rule_id(rule_id: &str) -> Option<&'static str> {
    RULE_IDS.into_iter().find(|canonical| *canonical == rule_id)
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
