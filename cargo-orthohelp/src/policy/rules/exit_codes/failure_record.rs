//! Typed parsing of one raw failure diagnostic record.
//!
//! A failure record is one JSON object carrying exactly one string `class`
//! and one unsigned byte `code`. The record is parsed straight from the
//! supplied bytes so a generic JSON value never collapses duplicate members
//! before detection. Any other member is ignored, which accepts localized
//! message fields a later contract may add.
//!
//! Parsing returns `None` for every malformed input; callers must not expose
//! the underlying error text, because it can echo the untrusted record.

use std::fmt;

use serde::de::{self, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

/// One parsed failure diagnostic record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FailureRecord {
    /// Reported exit class.
    pub(super) class: String,
    /// Reported numeric status, already bounded to an unsigned byte.
    pub(super) code: u8,
}

impl<'de> Deserialize<'de> for FailureRecord {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_map(FailureRecordVisitor)
    }
}

/// Map visitor that rejects missing and repeated `class` / `code` members.
struct FailureRecordVisitor;

impl<'de> Visitor<'de> for FailureRecordVisitor {
    type Value = FailureRecord;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .write_str("a JSON object with exactly one string `class` and one unsigned byte `code`")
    }

    fn visit_map<A>(self, mut access: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut class = None;
        let mut code = None;
        while let Some(key) = access.next_key::<String>()? {
            fill_member(&mut access, &mut class, &mut code, key.as_str())?;
        }
        let parsed_class = class.ok_or_else(|| de::Error::missing_field("class"))?;
        let parsed_code = code.ok_or_else(|| de::Error::missing_field("code"))?;
        Ok(FailureRecord {
            class: parsed_class,
            code: parsed_code,
        })
    }
}

/// Reads one map member into its slot or ignores an unknown member.
fn fill_member<'de, A>(
    access: &mut A,
    class: &mut Option<String>,
    code: &mut Option<u8>,
    key: &str,
) -> Result<(), A::Error>
where
    A: MapAccess<'de>,
{
    match key {
        "class" => fill_once(class, access.next_value::<String>()?, "class"),
        // `u8` rejects negatives, floats, strings, nulls and oversized
        // integers in one typed conversion, without any lossy narrowing before
        // the range check.
        "code" => fill_once(code, access.next_value::<u8>()?, "code"),
        _ => {
            access.next_value::<IgnoredAny>()?;
            Ok(())
        }
    }
}

/// Stores one member value, rejecting a second occurrence of the same field.
fn fill_once<T, E>(slot: &mut Option<T>, value: T, field: &'static str) -> Result<(), E>
where
    E: de::Error,
{
    if slot.is_some() {
        return Err(E::duplicate_field(field));
    }
    *slot = Some(value);
    Ok(())
}

/// Parses one raw record without echoing its text in any error.
pub(super) fn parse_record(bytes: &[u8]) -> Option<FailureRecord> {
    serde_json::from_slice::<FailureRecord>(bytes).ok()
}
