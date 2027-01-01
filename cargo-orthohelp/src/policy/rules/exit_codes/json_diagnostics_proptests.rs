//! Sampled property tests for the observed diagnostics rule.
//!
//! Records are generated from independent raw `(class, code)` pairs and
//! malformed token strings, translated through the JSON adapter, then compared
//! against a linear oracle that checks the observation contract directly. A
//! second property varies only an unrelated localized message to prove the
//! verdict is independent of prose.

use proptest::collection::vec;
use proptest::prelude::*;

use ortho_config::AgentCommand;
use ortho_config::agent_context::OutputContract;

use super::super::exit_codes_tests::{command_with_output, taxonomy};
use super::{DiagnosticRecord, check_json_diagnostics};
use crate::diagnostic_records::parse_record;
use crate::policy::{PolicyMode, PolicyReport};

/// Class names drawn by the generators, including one never declared.
const CLASSES: [&str; 5] = ["success", "usage", "tool_failure", "io_failure", "ghost"];

/// Codes drawn by the generators, including unmapped and boundary values.
const CODES: [u8; 7] = [0, 2, 5, 6, 7, 9, 255];

/// Malformed record spellings the generator chooses from.
const MALFORMED: [&[u8]; 12] = [
    b"",
    b"[]",
    b"null",
    b"\"text\"",
    br#"{"code":5}"#,
    br#"{"class":"usage"}"#,
    br#"{"class":"usage","class":"usage","code":5}"#,
    br#"{"class":"usage","code":5,"code":5}"#,
    br#"{"class":null,"code":5}"#,
    br#"{"class":"usage","code":"5"}"#,
    br#"{"class":"usage","code":5.0}"#,
    br#"{"class":"usage","code":-1}"#,
];

/// One generated record description before rendering to JSON bytes.
#[derive(Debug, Clone)]
enum RawRecord {
    /// A well-formed record with the given class and code.
    WellFormed { class: String, code: u8 },
    /// A fixed malformed record.
    Malformed { index: usize },
}

/// Strategy for one record description.
fn raw_record() -> impl Strategy<Value = RawRecord> {
    prop_oneof![
        (
            prop::sample::select(&CLASSES[..]).prop_map(str::to_owned),
            prop::sample::select(&CODES[..])
        )
            .prop_map(|(class, code)| RawRecord::WellFormed { class, code }),
        (0..MALFORMED.len()).prop_map(|index| RawRecord::Malformed { index }),
    ]
}

/// Returns the malformed bytes at `index`, falling back to the first sample
/// so the renderer never indexes the table directly.
fn malformed_at(index: usize) -> Vec<u8> {
    MALFORMED
        .get(index)
        .or_else(|| MALFORMED.first())
        .copied()
        .unwrap_or(&[])
        .to_vec()
}

/// Renders a raw record description into the bytes a caller would supply.
fn render(raw: &RawRecord, localized: bool) -> Vec<u8> {
    match raw {
        RawRecord::WellFormed { class, code } => {
            if localized {
                format!(
                    "{{\"class\":\"{class}\",\"code\":{code},\"message\":\"a localized sentence\"}}"
                )
                .into_bytes()
            } else {
                format!("{{\"class\":\"{class}\",\"code\":{code}}}").into_bytes()
            }
        }
        RawRecord::Malformed { index } => malformed_at(*index),
    }
}

/// Strategy for a valid, non-empty taxonomy and its linear mapping.
fn valid_taxonomy() -> impl Strategy<Value = (OutputContract, Vec<(u8, String)>)> {
    any::<u8>().prop_map(|bits| {
        let table = [
            ("success", 0u8),
            ("usage", 2),
            ("tool_failure", 5),
            ("io_failure", 7),
        ];
        let mut classes = Vec::new();
        let mut mapping = Vec::new();
        for (index, (name, code)) in table.iter().enumerate() {
            if bits & (1u8 << index) == 0 {
                continue;
            }
            classes.push((*name, "declared"));
            mapping.push((*code, (*name).to_owned()));
            if *name == "tool_failure" && bits & 0x10 != 0 {
                mapping.push((6, (*name).to_owned()));
            }
        }
        if classes.is_empty() {
            classes.push(("success", "declared"));
            mapping.push((0, "success".to_owned()));
        }
        let codes = mapping
            .iter()
            .map(|(code, class)| (*code, class.as_str()))
            .collect::<Vec<_>>();
        (taxonomy(&classes, &codes), mapping)
    })
}

/// Builds the command wrapping a generated taxonomy.
fn command_for(output: OutputContract) -> AgentCommand {
    command_with_output(&["probe"], Some(output))
}

/// Linear oracle for one record against an observed status and mapping.
fn oracle_record(mapping: &[(u8, String)], observed: u8, raw: &RawRecord) -> Option<&'static str> {
    match raw {
        RawRecord::Malformed { .. } => Some("json_diagnostic_invalid"),
        RawRecord::WellFormed { class, code } => {
            let expected = mapping
                .iter()
                .find(|(mapped, _)| *mapped == observed)
                .map(|(_, name)| name.as_str());
            if *code != observed || expected != Some(class.as_str()) {
                Some("json_diagnostic_mismatch")
            } else {
                None
            }
        }
    }
}

/// Asserts a report matches the oracle codes in order with consistent counts.
fn assert_report_matches(
    report: &PolicyReport,
    mode: PolicyMode,
    expected: &[Option<&'static str>],
) {
    let expected_codes = expected.iter().flatten().copied().collect::<Vec<_>>();
    let actual_codes = report
        .results
        .iter()
        .map(|finding| finding.code.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        actual_codes, expected_codes,
        "finding codes must match the oracle"
    );
    assert_eq!(report.summary.total, report.results.len(), "summary total");
    let count = report.results.len();
    let (warn, deny) = match mode {
        PolicyMode::Warn => (count, 0),
        _ => (0, count),
    };
    assert_eq!(report.summary.warn, warn, "warning count");
    assert_eq!(report.summary.deny, deny, "deny count");
}

proptest! {
    /// The rule agrees with the linear oracle for every generated record
    /// vector, and changing only a localized extra field leaves the report
    /// identical.
    #[test]
    fn records_match_the_linear_oracle(
        (output, mapping) in valid_taxonomy(),
        observed in 1u8..=255,
        raws in vec(raw_record(), 0..=8),
    ) {
        let command = command_for(output);
        let plain_bytes: Vec<Vec<u8>> = raws.iter().map(|raw| render(raw, false)).collect();
        let localized_bytes: Vec<Vec<u8>> = raws.iter().map(|raw| render(raw, true)).collect();
        let plain_records: Vec<DiagnosticRecord> =
            plain_bytes.iter().map(|bytes| parse_record(bytes)).collect();
        let localized_records: Vec<DiagnosticRecord> = localized_bytes
            .iter()
            .map(|bytes| parse_record(bytes))
            .collect();
        // An empty record vector cannot confirm a matching diagnostic, so the
        // rule reports one uncheckable finding rather than a silent pass.
        let expected: Vec<Option<&'static str>> = if raws.is_empty() {
            vec![Some("json_diagnostic_uncheckable")]
        } else {
            raws.iter()
                .map(|raw| oracle_record(&mapping, observed, raw))
                .collect()
        };
        for mode in [PolicyMode::Warn, PolicyMode::Deny] {
            let report = check_json_diagnostics(
                &command,
                Some(i32::from(observed)),
                &plain_records,
                mode,
            );
            assert_report_matches(&report, mode, &expected);
            let localized = check_json_diagnostics(
                &command,
                Some(i32::from(observed)),
                &localized_records,
                mode,
            );
            prop_assert_eq!(&report.results, &localized.results);
        }
        let off = check_json_diagnostics(
            &command,
            Some(i32::from(observed)),
            &plain_records,
            PolicyMode::Off,
        );
        prop_assert!(off.results.is_empty());
    }

    /// Absent or out-of-range statuses are never matched against records: they
    /// always produce the single uncheckable finding.
    #[test]
    fn unusable_status_is_always_uncheckable(
        (output, _mapping) in valid_taxonomy(),
        status in prop_oneof![Just(None), Just(Some(0)), Just(Some(261)), Just(Some(-1)), Just(Some(1000))],
        raws in vec(raw_record(), 1..=4),
    ) {
        let command = command_for(output);
        let records: Vec<DiagnosticRecord> = raws
            .iter()
            .map(|raw| parse_record(&render(raw, false)))
            .collect();
        let report = check_json_diagnostics(&command, status, &records, PolicyMode::Deny);
        prop_assert_eq!(report.results.len(), 1);
        prop_assert_eq!(
            report.results.first().map(|finding| finding.code.as_str()),
            Some("json_diagnostic_uncheckable")
        );
    }
}
