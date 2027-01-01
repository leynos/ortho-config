//! Shared decoding rules for the numeric `exit_codes` map.
//!
//! The documentation IR and the agent-context contract each own a separate
//! `ExitCode` record type, because their surrounding surfaces make different
//! tolerance promises. The numeric key grammar and duplicate-key rule are the
//! same on both, so only that key handling lives here; callers wrap this
//! helper in their own module-level deserializer so the record type stays
//! owned by the schema type that declares it.
//!
//! # Callers and limits
//!
//! The only callers are `docs::ir::output` and `agent_context::output`. Each
//! must wire this helper through a field's `deserialize_with`, which hands it
//! the original map entries. That matters because materializing the document
//! into a generic JSON value first would silently overwrite a duplicate key,
//! including one written with a different escape sequence for the same
//! decoded text.

use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;

use serde::Deserialize;
use serde::de::{Deserializer, Error as _, MapAccess, Visitor};

/// Deserializes an `exit_codes` map keyed by canonical decimal `u8` codes.
///
/// Missing and empty maps both decode as an empty map; the caller's
/// `#[serde(default)]` handles omission, while this function accepts `{}` and
/// rejects `null`. Keys must be the canonical decimal spelling of a number
/// from 0 through 255 with no sign, padding, separator, or leading zero. A
/// repeated decoded number is rejected even when the two JSON keys use
/// different escape spellings, because the map entry is consumed directly
/// from the input stream rather than from an intermediate map.
pub(crate) fn deserialize_exit_codes<'de, D, V>(
    deserializer: D,
) -> Result<BTreeMap<u8, V>, D::Error>
where
    D: Deserializer<'de>,
    V: Deserialize<'de>,
{
    deserializer.deserialize_map(ExitCodesVisitor::<V>(PhantomData))
}

/// Visitor collecting canonical numeric keys into an ordered map.
struct ExitCodesVisitor<V>(PhantomData<V>);

impl<'de, V> Visitor<'de> for ExitCodesVisitor<V>
where
    V: Deserialize<'de>,
{
    type Value = BTreeMap<u8, V>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a map of decimal exit codes to class records")
    }

    fn visit_map<A>(self, mut access: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut codes = BTreeMap::new();
        while let Some(key) = access.next_key::<String>()? {
            let code = canonical_code::<A::Error>(&key)?;
            let record = access.next_value::<V>()?;
            if codes.insert(code, record).is_some() {
                return Err(A::Error::custom(format!("duplicate exit code `{code}`")));
            }
        }
        Ok(codes)
    }
}

/// Parses one map key and requires its canonical decimal spelling.
///
/// Comparing the rendered number back against the decoded key rejects `"02"`,
/// `"+2"`, `" 2"`, `"2 "`, non-ASCII digits, and out-of-range values in one
/// check. Escape spellings such as `"\u0032"` decode to `"2"` and therefore
/// pass here; the duplicate check in the visitor catches them when `"2"` is
/// already present.
fn canonical_code<E>(key: &str) -> Result<u8, E>
where
    E: serde::de::Error,
{
    key.parse::<u8>()
        .ok()
        .filter(|code| code.to_string() == key)
        .ok_or_else(|| {
            E::custom(format!(
                "invalid exit code key `{key}`; expected a canonical decimal code from 0 through 255"
            ))
        })
}
