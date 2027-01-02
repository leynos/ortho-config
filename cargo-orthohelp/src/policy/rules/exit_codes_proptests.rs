//! Sampled property tests for the exit-code coverage rule.
//!
//! These are bounded regression checks over generated command vectors, not
//! proofs of completeness. They pin the contracts the oracle alone would not
//! catch: equal-path siblings stay independent, removing one alias uncovers
//! its target only when it was the last mapping, and explicit clean and
//! uncovered witnesses keep both sides of the predicate reachable.

use proptest::collection::vec;
use proptest::prelude::*;

use ortho_config::agent_context::{ExitClass, ExitCode, OutputContract, StdoutPurpose};
use ortho_config::{AgentCommand, AgentContext, InteractionMode, MutationEffect, RendererContract};

use super::exit_codes::check_exit_codes;
use super::exit_codes_proptests_support::{
    CODE_POOL, Expected, class_name, context, exit_class, oracle_for_context, output_block,
};
use crate::policy::PolicyMode;

/// Asserts one generated context's report matches the linear oracle.
fn assert_matches_oracle(context: &AgentContext) {
    for mode in [PolicyMode::Warn, PolicyMode::Deny] {
        let report = check_exit_codes(context, mode);
        let expected = oracle_for_context(context);
        assert_eq!(
            report.results.len(),
            expected.len(),
            "finding count must match the oracle in {mode} mode"
        );
        for (finding, (occurrence, expected_finding)) in report.results.iter().zip(&expected) {
            assert_eq!(
                finding.rule_id, "agent-native.output.exit-codes",
                "the stable rule identifier is part of the contract"
            );
            assert!(
                finding.message.starts_with(&format!(
                    "the command at position {occurrence} in command-path order"
                )),
                "finding must name command occurrence {occurrence}: {}",
                finding.message
            );
            match expected_finding {
                Expected::Invalid => assert_eq!(
                    finding.code, "exit_code_invalid",
                    "expected an invalid finding for occurrence {occurrence}"
                ),
                Expected::Missing(name) => {
                    assert_eq!(
                        finding.code, "exit_code_missing",
                        "expected a missing finding for occurrence {occurrence}"
                    );
                    assert!(
                        finding.message.contains(&format!("`{name}`")),
                        "finding must name uncovered class `{name}`: {}",
                        finding.message
                    );
                }
            }
        }
        assert_eq!(report.summary.total, report.results.len(), "summary total");
    }
    let off = check_exit_codes(context, PolicyMode::Off);
    assert!(
        off.results.is_empty(),
        "off mode must report nothing for generated contexts"
    );
}

/// A clean witness where every declared class owns a code.
fn clean_witness() -> AgentContext {
    let mut context = AgentContext::new("clean-witness");
    context.commands.push(command_with_taxonomy(
        &["clean"],
        Some(OutputContract {
            supports_json: Some(true),
            stdout: Some(StdoutPurpose::Data),
            stderr_diagnostics: Some(true),
            exit_classes: vec![
                ExitClass {
                    name: "success".to_owned(),
                    meaning: "finished".to_owned(),
                },
                ExitClass {
                    name: "usage".to_owned(),
                    meaning: "invalid invocation".to_owned(),
                },
            ],
            exit_codes: [
                (
                    0,
                    ExitCode {
                        class: "success".to_owned(),
                    },
                ),
                (
                    2,
                    ExitCode {
                        class: "usage".to_owned(),
                    },
                ),
            ]
            .into_iter()
            .collect(),
        }),
    ));
    context
}

/// An uncovered witness where one class has no mapping at all.
fn uncovered_witness() -> AgentContext {
    let mut context = AgentContext::new("uncovered-witness");
    context.commands.push(command_with_taxonomy(
        &["uncovered"],
        Some(OutputContract {
            supports_json: None,
            stdout: None,
            stderr_diagnostics: None,
            exit_classes: vec![ExitClass {
                name: "usage".to_owned(),
                meaning: "invalid invocation".to_owned(),
            }],
            exit_codes: std::collections::BTreeMap::default(),
        }),
    ));
    context
}

/// Builds a command from a path and optional output block.
fn command_with_taxonomy(path: &[&str], output: Option<OutputContract>) -> AgentCommand {
    let mut cmd = command_from_path(path);
    cmd.output = output;
    cmd
}

/// Builds an inert command with the supplied path.
fn command_from_path(path: &[&str]) -> AgentCommand {
    AgentCommand {
        path: path.iter().map(|segment| (*segment).to_owned()).collect(),
        summary: None,
        canonical_verb: None,
        inputs: Vec::new(),
        output_modes: Vec::new(),
        interaction_mode: InteractionMode::NonInteractive,
        mutation_effect: MutationEffect::ReadOnly,
        bypass_flag: None,
        dry_run_flag: None,
        async_submission: None,
        delivery_route: None,
        pagination: None,
        examples: Vec::new(),
        renderer: RendererContract::default(),
        output: None,
    }
}

/// Builds a complete, valid taxonomy with optional aliases.
///
/// `bits` selects which classes are declared; the success class, when present,
/// owns code `0` only, and each failure class owns its own positive code. The
/// optional alias adds code `10` to the last failure class when present.
fn complete_taxonomy(bits: u8, add_alias: bool) -> OutputContract {
    let table = [
        ("success", 0u8),
        ("usage", 2),
        ("io_failure", 5),
        ("tool", 6),
    ];
    let mut classes = Vec::new();
    let mut codes = Vec::new();
    for (index, (name, code)) in table.iter().enumerate() {
        let selected = bits & (1u8 << index) != 0;
        if !selected {
            continue;
        }
        classes.push(ExitClass {
            name: (*name).to_owned(),
            meaning: "declared".to_owned(),
        });
        codes.push((
            *code,
            ExitCode {
                class: (*name).to_owned(),
            },
        ));
    }
    if add_alias && let Some(target) = classes.iter().rev().find(|class| class.name != "success") {
        codes.push((
            10,
            ExitCode {
                class: target.name.clone(),
            },
        ));
    }
    OutputContract {
        supports_json: None,
        stdout: None,
        stderr_diagnostics: None,
        exit_classes: classes,
        exit_codes: codes.into_iter().collect(),
    }
}

/// Builds a context whose commands all share one path with distinct
/// declarations, so equal-path ties are exercised.
fn same_path_siblings(first: OutputContract, second: OutputContract) -> AgentContext {
    let mut context = AgentContext::new("sibling-proptest");
    context
        .commands
        .push(command_with_taxonomy(&["shared"], Some(first)));
    context
        .commands
        .push(command_with_taxonomy(&["shared"], Some(second)));
    context
}

proptest! {
    /// The production report matches the linear oracle for every generated
    /// context, including repeated paths, aliases, invalid shapes and absent
    /// blocks. Explicit clean and uncovered witnesses keep both sides of the
    /// predicate reachable.
    #[test]
    fn findings_match_a_linear_oracle(context in prop_oneof![
        Just(clean_witness()),
        Just(uncovered_witness()),
        context(),
    ]) {
        assert_matches_oracle(&context);
    }

    /// Reordering declared code pairs leaves the verdict unchanged, because
    /// the mapping is a set of unique codes rather than an ordered list.
    #[test]
    fn permuting_code_pairs_preserves_the_report(
        classes in vec(exit_class(), 0..=4),
        entries in vec((any::<bool>(), class_name()), CODE_POOL.len()),
    ) {
        let pairs: Vec<(u8, ExitCode)> = CODE_POOL
            .iter()
            .zip(entries)
            .filter_map(|(code, (include, class))| {
                include.then_some((*code, ExitCode { class }))
            })
            .collect();
        let mut reversed = pairs.clone();
        reversed.reverse();
        let base = OutputContract {
            supports_json: None,
            stdout: None,
            stderr_diagnostics: None,
            exit_classes: classes.clone(),
            exit_codes: pairs.into_iter().collect(),
        };
        let permuted = OutputContract {
            exit_codes: reversed.into_iter().collect(),
            ..base.clone()
        };
        let first = check_exit_codes(&context_with_output(base), PolicyMode::Deny);
        let second = check_exit_codes(&context_with_output(permuted), PolicyMode::Deny);
        prop_assert_eq!(first.results, second.results);
    }

    /// Equal-path occurrences keep their own declarations and encounter
    /// order: the second command is never covered by the first.
    #[test]
    fn same_path_siblings_are_evaluated_independently(
        first in output_block(),
        second in output_block(),
    ) {
        let context = same_path_siblings(first, second);
        assert_matches_oracle(&context);
    }

    /// Removing one code uncovers only its target class, and only when no
    /// alias for that class remains.
    #[test]
    fn removing_one_mapping_only_uncovers_its_target_when_last_alias(
        bits in any::<u8>(),
        add_alias in any::<bool>(),
        choice in any::<prop::sample::Index>(),
    ) {
        let complete = complete_taxonomy(bits, add_alias);
        let codes = complete.exit_codes.clone();
        prop_assume!(!codes.is_empty());
        let mut reduced = complete.clone();
        let mut keys = codes.keys().copied().collect::<Vec<_>>();
        keys.sort_unstable();
        let target_code = *choice.get(&keys);
        reduced.exit_codes.remove(&target_code);
        let context = context_with_output(reduced);
        assert_matches_oracle(&context);
    }
}

/// Wraps one output block in a single-command context.
fn context_with_output(output: OutputContract) -> AgentContext {
    let mut context = AgentContext::new("exit-code-single");
    context
        .commands
        .push(command_with_taxonomy(&["single"], Some(output)));
    context
}

/// Explicit witness check: clean is silent and uncovered reports exactly its
/// missing class in deny mode.
#[test]
fn explicit_clean_and_uncovered_witnesses_are_reachable() {
    let clean = check_exit_codes(&clean_witness(), PolicyMode::Deny);
    assert!(
        clean.results.is_empty(),
        "the clean witness must produce no findings"
    );
    let uncovered = check_exit_codes(&uncovered_witness(), PolicyMode::Deny);
    assert_eq!(
        uncovered.results.len(),
        1,
        "the uncovered witness must produce exactly one finding"
    );
    assert_eq!(
        uncovered.results.first().map(|f| f.code.as_str()),
        Some("exit_code_missing"),
        "the uncovered witness must report a missing code"
    );
}
