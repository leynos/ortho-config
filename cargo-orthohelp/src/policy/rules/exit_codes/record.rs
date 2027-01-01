//! Typed observed failure records consumed by the diagnostics rule.
//!
//! These are the domain concepts the observed diagnostics rule compares with
//! a command's declared taxonomy. The JSON wire contract lives in the adapter
//! module `cargo_orthohelp::diagnostic_records`, which classifies each framed
//! record as parsed or malformed before the rule runs; the rule only
//! interprets the typed result.

/// One well-formed failure diagnostic record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailureRecord {
    /// Reported exit class.
    pub class: String,
    /// Reported numeric status, already bounded to an unsigned byte.
    pub code: u8,
}

/// One observed failure record as the diagnostics rule consumes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticRecord {
    /// A record the adapter read into the contract's typed fields.
    Parsed(FailureRecord),
    /// A raw record the adapter could not parse into the record contract.
    Malformed,
}
