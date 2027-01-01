//! Strict wire parsing for per-rule severity tables.
//!
//! This adapter translates the Cargo-metadata `rules` table into the
//! serde-free domain [`RuleLevels`] owned by [`crate::policy::levels`]. It
//! keeps only serialization, deserialization and bounded wire diagnostics;
//! rule identifiers, level policy and evaluator inputs live in the domain
//! module.

use std::collections::BTreeMap;
use std::fmt;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::policy::PolicySeverity;
use crate::policy::levels::{RuleLevels, canonical_rule_id};

impl Serialize for RuleLevels {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(self.len()))?;
        for (rule_id, level) in self.iter() {
            map.serialize_entry(rule_id, &level)?;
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
        RuleLevels::try_new(levels).map_err(|_| {
            serde::de::Error::custom("policy rules table contains an unknown rule identifier")
        })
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
