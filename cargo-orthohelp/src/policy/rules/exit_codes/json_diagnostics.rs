//! Observed failure diagnostics rule for the exit-code taxonomy.
//!
//! This module implements `agent-native.output.json-diagnostics`. It compares
//! the typed failure records of one failed invocation with the selected
//! command's declared taxonomy and the observed process status. The checker
//! owns no subprocess, stream capture, framing or JSON parsing: the caller
//! supplies the command identity, the real process status and the complete
//! failure records already classified as parsed or malformed by the JSON
//! adapter (`cargo_orthohelp::diagnostic_records`), and the rule cannot
//! establish provenance or notice a withheld record.
//!
//! A record is checked only when the observation is checkable at all: the
//! selected command declares a non-empty, valid taxonomy, the process exited
//! normally with a status in `1..=255`, and at least one record was supplied.
//! An absent, a zero or an out-of-range status never matches, and absent
//! records are never counted as checked. Every uncheckable observation yields
//! one `json_diagnostic_uncheckable` finding instead.
//!
//! Malformed records are already marked by the adapter, so the rule never sees
//! raw bytes; a well-formed record carries only the typed `class` and `code`
//! fields. Messages name only the command path, the one-based record index,
//! the observed status and the declared expectation; record text, which is
//! untrusted and may carry secrets, is never echoed.

use std::collections::BTreeMap;

use ortho_config::AgentCommand;
use ortho_config::agent_context::{ExitCode, OutputContract};

use super::record::{DiagnosticRecord, FailureRecord};
use super::{is_valid_class_name, severity_for, taxonomy_defects};
use crate::policy::{PolicyMode, PolicyReport, PolicyResult, PolicySeverity, Vocabulary};

/// Stable policy rule identifier for observed failure diagnostics.
const RULE_ID: &str = "agent-native.output.json-diagnostics";

/// Machine-readable code for an observation that cannot be checked.
const UNCHECKABLE_CODE: &str = "json_diagnostic_uncheckable";

/// Machine-readable code for a malformed record.
const INVALID_CODE: &str = "json_diagnostic_invalid";

/// Machine-readable code for a well-formed record that disagrees.
const MISMATCH_CODE: &str = "json_diagnostic_mismatch";

/// Inclusive bounds of a failure process status that can be checked.
const FAILURE_STATUS_RANGE: std::ops::RangeInclusive<i32> = 1..=255;

/// Compares typed observed failure records with the selected command's
/// taxonomy.
///
/// [`PolicyMode::Off`] returns an empty report without inspecting any record,
/// so malformed input is silently skipped when the rule is disabled. In `warn`
/// and `deny` modes the function is total and reports:
///
/// - one `json_diagnostic_uncheckable` finding when the observation cannot be
///   checked: no declared taxonomy, an empty or contradictory taxonomy, an
///   absent, zero or out-of-range process status, or no records;
/// - otherwise one finding per bad record, in input order, with its one-based
///   index: `json_diagnostic_invalid` when the adapter marked the record
///   [`DiagnosticRecord::Malformed`], and `json_diagnostic_mismatch` when a
///   well-formed record disagrees with the observed status or the status has
///   no mapping.
///
/// A clean non-empty observation produces no findings; an absent or empty
/// observation never does. Every report advertises the canonical vocabulary.
///
/// # Examples
///
/// A matching record is clean, and a wrong class is reported once:
///
/// ```
/// use cargo_orthohelp::diagnostic_records::parse_record;
/// use cargo_orthohelp::policy::PolicyMode;
/// use cargo_orthohelp::policy::rules::exit_codes::check_json_diagnostics;
/// use ortho_config::AgentCommand;
///
/// let command: AgentCommand = serde_json::from_value(serde_json::json!({
///     "path": ["demo", "run"],
///     "interaction_mode": "non_interactive",
///     "mutation_effect": "read_only",
///     "output": {
///         "exit_classes": [
///             {"name": "usage", "meaning": "the invocation was invalid"},
///             {"name": "tool_failure", "meaning": "a dependency failed"}
///         ],
///         "exit_codes": {"2": {"class": "usage"}, "5": {"class": "tool_failure"}}
///     }
/// }))
/// .expect("the example command should decode");
///
/// let good = parse_record(br#"{"class":"tool_failure","code":5}"#);
/// let bad = parse_record(br#"{"class":"usage","code":5}"#);
///
/// let clean = check_json_diagnostics(&command, Some(5), &[good], PolicyMode::Deny);
/// assert!(clean.results.is_empty(), "a matching record must be clean");
///
/// let report = check_json_diagnostics(&command, Some(5), &[bad], PolicyMode::Deny);
/// assert_eq!(report.summary.deny, 1, "one deny finding is expected");
/// assert_eq!(
///     report.results.first().map(|finding| finding.code.as_str()),
///     Some("json_diagnostic_mismatch"),
///     "a wrong class must be reported as a mismatch"
/// );
/// ```
#[must_use]
pub fn check_json_diagnostics(
    command: &AgentCommand,
    status: Option<i32>,
    records: &[DiagnosticRecord],
    mode: PolicyMode,
) -> PolicyReport {
    if mode == PolicyMode::Off {
        return PolicyReport::with_details(mode, Vec::new(), Vec::new(), Vocabulary::canonical());
    }
    let severity = severity_for(mode);
    let results = observation_findings(command, status, records, severity);
    PolicyReport::with_details(mode, results, Vec::new(), Vocabulary::canonical())
}

/// Collects the findings for one observation at the mode's severity.
///
/// The observation is checked only when a usable taxonomy, a failure status
/// and at least one record all exist; every other combination yields one
/// uncheckable finding explaining each missing input.
fn observation_findings(
    command: &AgentCommand,
    status: Option<i32>,
    records: &[DiagnosticRecord],
    severity: PolicySeverity,
) -> Vec<PolicyResult> {
    let mut reasons = Vec::new();
    let taxonomy = checkable_taxonomy(command.output.as_ref(), &mut reasons);
    let observed = checkable_status(status, &mut reasons);
    if records.is_empty() {
        reasons.push("no failure records were supplied".to_owned());
    }
    match (taxonomy, observed) {
        (Some(mapping), Some(observed_code)) if !records.is_empty() => {
            let target = CheckTarget {
                command,
                mapping,
                observed: observed_code,
            };
            check_records(&target, records, severity)
        }
        _ => vec![PolicyResult::new(
            RULE_ID,
            UNCHECKABLE_CODE,
            severity,
            uncheckable_message(command, &reasons),
        )],
    }
}

/// Checks every supplied record in input order.
fn check_records(
    target: &CheckTarget<'_>,
    records: &[DiagnosticRecord],
    severity: PolicySeverity,
) -> Vec<PolicyResult> {
    records
        .iter()
        .enumerate()
        .filter_map(|(index, record)| check_record(target, index + 1, record))
        .map(|finding| finding.with_severity(severity))
        .collect()
}

/// Returns the declared mapping when the taxonomy is non-empty and valid.
///
/// A taxonomy that is absent, empty or contradictory cannot check a record,
/// because there would be no reliable mapping to compare against. An uncovered
/// class that has at least one valid code does not block checking a record for
/// another class; coverage remains the static rule's responsibility.
fn checkable_taxonomy<'a>(
    output: Option<&'a OutputContract>,
    reasons: &mut Vec<String>,
) -> Option<&'a BTreeMap<u8, ExitCode>> {
    let Some(contract) = output else {
        reasons.push("the command declares no exit-code taxonomy".to_owned());
        return None;
    };
    if contract.exit_classes.is_empty() && contract.exit_codes.is_empty() {
        reasons.push("the command declares no exit-code taxonomy".to_owned());
        return None;
    }
    if !taxonomy_defects(&contract.exit_classes, &contract.exit_codes).is_empty() {
        reasons.push("the declared exit-code taxonomy is invalid".to_owned());
        return None;
    }
    if contract.exit_codes.is_empty() {
        reasons.push("the declared exit-code taxonomy maps no numeric code".to_owned());
        return None;
    }
    Some(&contract.exit_codes)
}

/// Narrows a usable failure status after checking its range in `i32`.
///
/// A `None` status means the process did not exit normally, so a signal and an
/// ordinary failure stay distinguishable and never compare equal. Zero denotes
/// success and is not a failure observation; anything outside `1..=255` cannot
/// be represented as a portable byte status.
fn checkable_status(status: Option<i32>, reasons: &mut Vec<String>) -> Option<u8> {
    let Some(observed_status) = status else {
        reasons.push(
            "no normal exit status was observed, so the process may have been terminated by a signal"
                .to_owned(),
        );
        return None;
    };
    if observed_status == 0 {
        reasons
            .push("the observed status is 0, which denotes success rather than failure".to_owned());
        return None;
    }
    if !FAILURE_STATUS_RANGE.contains(&observed_status) {
        reasons.push(format!(
            "the observed status {observed_status} is outside the portable failure range 1 through 255"
        ));
        return None;
    }
    u8::try_from(observed_status).ok()
}

/// The command identity, mapping and status shared by every record check.
struct CheckTarget<'a> {
    /// Command whose taxonomy is being checked.
    command: &'a AgentCommand,
    /// Declared code-to-class mapping for the command.
    mapping: &'a BTreeMap<u8, ExitCode>,
    /// Observed process status narrowed to a portable failure byte.
    observed: u8,
}

/// Checks one record against the mapping and observed status.
///
/// A record the adapter marked malformed is invalid; a well-formed record is a
/// mismatch when its code differs from the observed status, the status has no
/// declared mapping, or the declared class for that status differs from the
/// reported class.
fn check_record(
    target: &CheckTarget<'_>,
    position: usize,
    record: &DiagnosticRecord,
) -> Option<Finding> {
    let DiagnosticRecord::Parsed(FailureRecord { class, code }) = record else {
        return Some(Finding::invalid(invalid_record_message(
            target.command,
            target.observed,
            position,
        )));
    };
    let Some(declared) = target.mapping.get(&target.observed) else {
        return Some(Finding::mismatch(unmapped_status_message(
            target.command,
            target.observed,
            position,
        )));
    };
    if *code != target.observed {
        return Some(Finding::mismatch(wrong_code_message(
            target.command,
            target.observed,
            *code,
            position,
        )));
    }
    if class != &declared.class {
        return Some(Finding::mismatch(wrong_class_message(
            target.command,
            declared,
            target.observed,
            position,
        )));
    }
    None
}

/// A finding plus the machine code that distinguishes its category.
struct Finding {
    /// Machine-readable code.
    code: &'static str,
    /// Human-readable explanation.
    message: String,
}

impl Finding {
    /// Builds an invalid-record finding.
    const fn invalid(message: String) -> Self {
        Self {
            code: INVALID_CODE,
            message,
        }
    }

    /// Builds a mismatch finding.
    const fn mismatch(message: String) -> Self {
        Self {
            code: MISMATCH_CODE,
            message,
        }
    }

    /// Projects the finding into the report with the mode's severity.
    fn with_severity(self, severity: PolicySeverity) -> PolicyResult {
        PolicyResult::new(RULE_ID, self.code, severity, self.message)
    }
}

/// Explains which observation inputs prevented a check.
fn uncheckable_message(command: &AgentCommand, reasons: &[String]) -> String {
    format!(
        "command `{}` cannot be checked against failure diagnostics: {}; supply a non-empty valid exit-code taxonomy, the normal process exit status from 1 through 255, and the complete failure records",
        command.path.join(" "),
        reasons.join("; ")
    )
}

/// Explains a malformed record without repeating its bytes.
fn invalid_record_message(command: &AgentCommand, observed: u8, position: usize) -> String {
    format!(
        "command `{}` exited with status {observed} but failure record {position} was not one JSON object carrying one string `class` and one unsigned integer `code`; emit one JSON object per failure record with top-level `class` and numeric `code` matching the declared taxonomy",
        command.path.join(" ")
    )
}

/// Explains a reported status that the taxonomy never mapped.
fn unmapped_status_message(command: &AgentCommand, observed: u8, position: usize) -> String {
    format!(
        "command `{}` exited with status {observed}, which its declared exit-code taxonomy does not map, but failure record {position} reports a class; declare `output(exit_code(code = {observed}, class = \"…\"))` for that status or correct the reported code",
        command.path.join(" ")
    )
}

/// Explains a record whose code differs from the observed process status.
fn wrong_code_message(
    command: &AgentCommand,
    observed: u8,
    reported: u8,
    position: usize,
) -> String {
    format!(
        "command `{}` exited with status {observed} but failure record {position} reports code {reported}; report the observed process status as `code`",
        command.path.join(" ")
    )
}

/// Explains a record whose class differs from the mapped class.
///
/// The declared class is echoed only when it matches the protocol grammar, so
/// a hand-built context cannot place arbitrary text into a finding message.
fn wrong_class_message(
    command: &AgentCommand,
    declared: &ExitCode,
    observed: u8,
    position: usize,
) -> String {
    let expected = if is_valid_class_name(&declared.class) {
        format!("class `{}`", declared.class)
    } else {
        "a different class".to_owned()
    };
    format!(
        "command `{}` exited with status {observed}, which its declared taxonomy maps to {expected}, but failure record {position} reports another class; report the mapped class for status {observed} or correct the mapping",
        command.path.join(" ")
    )
}
