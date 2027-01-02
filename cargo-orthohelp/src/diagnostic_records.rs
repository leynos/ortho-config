//! Adapter from framed JSON failure records to typed diagnostic records.
//!
//! A failure record is one JSON object carrying exactly one string `class`
//! and one unsigned byte `code`. This module owns that wire contract: it
//! parses a supplied framed record straight from its bytes so a generic JSON
//! value never collapses duplicate members before detection, ignores any other
//! member (so localized message fields a later contract may add are accepted),
//! validates the whole record as UTF-8, including ignored members whose text
//! the parser never decodes, and maps every parse failure to
//! [`DiagnosticRecord::Malformed`] without exposing the underlying error text,
//! which can echo untrusted record content.
//!
//! The policy rule [`check_json_diagnostics`] consumes only the typed
//! [`DiagnosticRecord`] values this adapter produces and performs no byte
//! parsing of its own.
//!
//! # Callers and limits
//!
//! Callers translate each framed record from their own transport (for example
//! one stderr line per record) with [`parse_record`], then pass the resulting
//! typed slice to the rule. This adapter does not frame streams, spawn
//! processes, or decide policy severity, and it is the only place that reads
//! the observed-diagnostic JSON wire format.
//!
//! [`check_json_diagnostics`]: crate::policy::rules::exit_codes::check_json_diagnostics

use std::fmt;

use serde::de::{self, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::policy::rules::exit_codes::{DiagnosticRecord, FailureRecord};

/// Parses one framed JSON failure record into a typed diagnostic record.
///
/// A record is accepted only when it is exactly one JSON object carrying one
/// string `class` and one unsigned byte `code`; any other member is ignored.
/// Duplicate `class` or `code` members, missing members, wrong types, trailing
/// JSON, and invalid UTF-8 all yield [`DiagnosticRecord::Malformed`].
///
/// The whole record must be valid UTF-8 before JSON parsing starts. This is
/// deliberately stricter than the JSON grammar: `serde_json` skips unknown
/// members through `IgnoredAny` without validating the UTF-8 of their string
/// values, so an ignored `message` holding a stray byte would otherwise pass
/// unnoticed (the ignored-skip path validates only escape syntax, not the
/// bytes around it).
///
/// # Examples
///
/// ```
/// use cargo_orthohelp::diagnostic_records::parse_record;
/// use cargo_orthohelp::policy::rules::exit_codes::DiagnosticRecord;
///
/// let parsed = parse_record(br#"{"class":"tool_failure","code":5}"#);
/// assert!(matches!(parsed, DiagnosticRecord::Parsed(_)));
/// assert_eq!(
///     parse_record(br#"{"class":"tool_failure","code":5,"code":5}"#),
///     DiagnosticRecord::Malformed,
///     "a duplicate code member must be rejected"
/// );
/// assert_eq!(
///     parse_record(b"{\"class\":\"tool_failure\",\"code\":5,\"message\":\"\xff\"}"),
///     DiagnosticRecord::Malformed,
///     "invalid UTF-8 in an ignored member must be rejected"
/// );
/// ```
#[must_use]
pub fn parse_record(bytes: &[u8]) -> DiagnosticRecord {
    if std::str::from_utf8(bytes).is_err() {
        return DiagnosticRecord::Malformed;
    }
    match serde_json::from_slice::<RawFailureRecord>(bytes) {
        Ok(raw) => DiagnosticRecord::Parsed(FailureRecord {
            class: raw.class,
            code: raw.code,
        }),
        Err(_) => DiagnosticRecord::Malformed,
    }
}

/// One raw record decoded before its fields cross the adapter boundary.
#[derive(Debug)]
struct RawFailureRecord {
    /// Reported exit class.
    class: String,
    /// Reported numeric status, already bounded to an unsigned byte.
    code: u8,
}

impl<'de> Deserialize<'de> for RawFailureRecord {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_map(RawFailureRecordVisitor)
    }
}

/// Map visitor that rejects missing and repeated `class` / `code` members.
struct RawFailureRecordVisitor;

impl<'de> Visitor<'de> for RawFailureRecordVisitor {
    type Value = RawFailureRecord;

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
        Ok(RawFailureRecord {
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
