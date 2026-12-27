//! Property tests for YAML resource admission.
//!
//! `yaml_budget.rs` states each exact threshold. These properties cover counts
//! around and between them, and ceilings that interact.
//!
//! Two configured ceilings have no property of their own, because a lower one
//! always rejects first: `flow_nesting_limit` (behind `max_depth`) and, for
//! the documents built here, `max_replay_stack_depth`.

use crate::file::SaphyrYaml;
use figment::Provider;
use proptest::prelude::*;
use std::fmt::Write as _;

/// Parse an inline document through the provider, keeping only the message.
fn parse(document: &str) -> Result<(), String> {
    SaphyrYaml::string("budget.yaml", document)
        .data()
        .map(drop)
        .map_err(|error| error.to_string())
}

/// Require the verdict `admitted` predicts, with a located error on rejection.
fn check_verdict(document: &str, admitted: bool) -> Result<(), TestCaseError> {
    match parse(document) {
        Ok(()) => prop_assert!(admitted, "accepted excess YAML work"),
        Err(message) => {
            prop_assert!(!admitted, "rejected admissible YAML: {message}");
            prop_assert!(message.contains("budget.yaml"), "no file in {message}");
            prop_assert!(message.contains("line "), "no line in {message}");
        }
    }
    Ok(())
}

/// Nest a scalar in flow sequences and mappings, one level per entry.
fn nested(levels: &[bool]) -> String {
    let open: String = levels
        .iter()
        .map(|&is_map| if is_map { "{k: " } else { "[" })
        .collect();
    let close: String = levels
        .iter()
        .rev()
        .map(|&is_map| if is_map { '}' } else { ']' })
        .collect();
    format!("{open}0{close}")
}

/// Define `anchors` scalar anchors and alias each of them `uses` times.
fn aliased(anchors: usize, uses: usize) -> String {
    let mut text = String::new();
    for index in 0..anchors {
        writeln!(text, "key{index}: &a{index} 1").expect("writing to a String");
    }
    text.push_str("copies:\n");
    for index in 0..anchors {
        for _ in 0..uses {
            writeln!(text, "  - *a{index}").expect("writing to a String");
        }
    }
    if anchors == 0 || uses == 0 {
        text.push_str("  - 0\n");
    }
    text
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    // The top-level mapping is the first of the 32 admitted levels.
    #[test]
    fn depth_is_admitted_up_to_the_ceiling(
        levels in prop::collection::vec(any::<bool>(), 0..80),
    ) {
        let document = format!("items: {}", nested(&levels));
        check_verdict(&document, levels.len() <= 31)?;
    }

    // Depth, anchor, per-anchor expansion and total alias ceilings together.
    #[test]
    fn combined_anchor_work_is_admitted_only_within_every_ceiling(
        levels in prop::collection::vec(any::<bool>(), 0..40),
        anchors in 0_usize..70,
        uses in 0_usize..36,
    ) {
        let document = format!("nest: {}\n{}", nested(&levels), aliased(anchors, uses));
        let admitted = levels.len() <= 31
            && anchors <= 64
            && (anchors == 0 || uses <= 32)
            && anchors * uses <= 256;
        check_verdict(&document, admitted)?;
    }

    #[test]
    fn a_second_document_is_rejected(documents in 1_usize..5) {
        let text = "---\nkey: 1\n".repeat(documents);
        prop_assert_eq!(parse(&text).is_ok(), documents == 1);
    }

    // The key contributes its five bytes to the two MiB of scalar text.
    #[test]
    fn scalar_bytes_are_admitted_up_to_the_ceiling(
        over in any::<bool>(),
        distance in 0_usize..4096,
    ) {
        let ceiling = 2 * 1024 * 1024 - "value".len();
        let length = if over { ceiling + 1 + distance } else { ceiling - distance };
        check_verdict(&format!("value: {}\n", "a".repeat(length)), !over)?;
    }

    // Empty sequences cost two events and one node, so events run out first.
    #[test]
    fn events_are_bounded(count in prop_oneof![0_usize..16_000, 16_500_usize..20_000]) {
        let document = format!("items:\n{}", "  - []\n".repeat(count));
        check_verdict(&document, count < 16_000)?;
    }
}
