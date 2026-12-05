//! Deterministic mutation controls and witnesses for the vocabulary properties.
//!
//! [`findings_match_the_specification`](super::vocabulary_proptests::findings_match_the_specification)
//! compares the rule with an independent oracle, and that comparison only means
//! something if changing the rule or the oracle changes the prediction. Each
//! control here holds one input fixed and degrades one side, so the
//! disagreement has a witness on that exact input rather than only across two
//! different generated cases.
//!
//! The witness test at the end asserts that fixed, hand-built inputs reach every
//! class the generator must cover. Without it a generator that stopped
//! producing, say, an `--output json` input would leave the property passing
//! over a narrower domain than the contracts claim.

use ortho_config::agent_context::PolicyException as WireException;
use ortho_config::{AgentCommand, AgentInput, InteractionMode, MutationEffect};
use pretty_assertions::assert_eq;

use super::vocabulary::check_vocabulary;
use super::vocabulary_models::{Expected, comparable, context, oracle};
use crate::policy::PolicyMode;

/// Builds an input with the supplied long name and declared values.
fn input(long: &str, values: &[&str]) -> AgentInput {
    AgentInput {
        name: long.trim_start_matches('-').to_owned(),
        long: Some(long.to_owned()),
        value_type: None,
        required: false,
        default: None,
        enum_values: values.iter().map(|value| (*value).to_owned()).collect(),
    }
}

/// Builds a command with the supplied inputs.
fn command(path: &[&str], inputs: Vec<AgentInput>) -> AgentCommand {
    AgentCommand {
        path: path.iter().map(|segment| (*segment).to_owned()).collect(),
        summary: None,
        canonical_verb: None,
        inputs,
        output_modes: Vec::new(),
        interaction_mode: InteractionMode::NonInteractive,
        mutation_effect: MutationEffect::ReadOnly,
        bypass_flag: None,
        dry_run_flag: None,
        async_submission: None,
        delivery_route: None,
        pagination: None,
        examples: Vec::new(),
        renderer: ortho_config::RendererContract::default(),
        output: None,
    }
}

/// Builds a wire exception.
fn exception(kind: &str, name: &str, path: Option<&str>) -> WireException {
    WireException {
        kind: kind.to_owned(),
        name: name.to_owned(),
        command_path: path.map(str::to_owned),
    }
}

/// Sorts findings so the comparison ignores report order.
fn sorted(mut findings: Vec<Expected>) -> Vec<Expected> {
    findings.sort();
    findings
}

/// An oracle that ignores the exception scope, covering every path.
fn scope_blind_oracle(
    commands: &[AgentCommand],
    exceptions: &[WireException],
    mode: PolicyMode,
) -> Vec<Expected> {
    let globals = exceptions
        .iter()
        .map(|exception| WireException {
            command_path: None,
            ..exception.clone()
        })
        .collect::<Vec<_>>();
    oracle(commands, &globals, mode)
}

#[test]
fn a_scope_blind_oracle_disagrees_on_a_scoped_exception() {
    // A scope-blind oracle excuses `info` everywhere, so on a context with one
    // excused command and one unexcused command it predicts fewer findings than
    // the rule reports. That is the difference the property's scope dimension
    // must be able to see.
    let commands = vec![
        command(&["widgets", "info"], Vec::new()),
        command(&["gadgets", "info"], Vec::new()),
    ];
    let exceptions = vec![exception("verb", "info", Some("widgets info"))];
    let report = check_vocabulary(
        &context(commands.clone(), exceptions.clone()),
        PolicyMode::Deny,
    );

    assert_eq!(
        report.results.len(),
        1,
        "only the unexcused command may be reported"
    );
    assert_eq!(
        comparable(&report),
        oracle(&commands, &exceptions, PolicyMode::Deny),
        "the honest oracle must agree with the rule on this input"
    );
    assert_ne!(
        comparable(&report),
        scope_blind_oracle(&commands, &exceptions, PolicyMode::Deny),
        "ignoring the exception scope must change the prediction"
    );
}

#[test]
fn an_oracle_missing_the_output_spelling_disagrees() {
    // `--output json` is the second value-sensitive spelling. An oracle that
    // knew only `--format` would report nothing here, so this input keeps the
    // `output` branch of contract C2 load-bearing.
    let commands = vec![command(
        &["widgets", "export"],
        vec![input("output", &["json"])],
    )];
    let report = check_vocabulary(&context(commands.clone(), Vec::new()), PolicyMode::Deny);

    assert_eq!(report.results.len(), 1, "`--output json` must be reported");

    let format_only =
        |observed: &[AgentCommand], exceptions: &[WireException], mode: PolicyMode| {
            oracle(observed, exceptions, mode)
                .into_iter()
                .filter(|(message, _, _)| !message.contains("--output"))
                .collect::<Vec<_>>()
        };
    assert_ne!(
        comparable(&report),
        format_only(&commands, &[], PolicyMode::Deny),
        "dropping the `output` spelling must change the prediction"
    );
}

#[test]
fn a_case_sensitive_oracle_agrees_on_lowercase_and_disagrees_on_capitalized() {
    // The override records the author's spelling verbatim, so `enum(Json)` is
    // the same declaration as `enum(json)`. The control restates the table with
    // an exact comparison rather than deleting findings, so it shows the fault
    // precisely: it agrees on lowercase `json` and disagrees on `Json`.
    let case_sensitive = |values: &[&str]| values.contains(&"json").then_some("--json");

    assert_eq!(
        case_sensitive(&["json"]),
        Some("--json"),
        "an exact comparison must still accept lowercase `json`"
    );
    assert_eq!(
        case_sensitive(&["Json"]),
        None,
        "an exact comparison must miss `Json`, which is the fault this control models"
    );

    let commands = vec![command(
        &["widgets", "export"],
        vec![input("format", &["Json"])],
    )];
    let report = check_vocabulary(&context(commands.clone(), Vec::new()), PolicyMode::Deny);
    assert_eq!(report.results.len(), 1, "`--format Json` must be reported");

    // The same input judged by the case-sensitive rule would report nothing, so
    // the production rule and the modelled fault differ on exactly this case.
    let faulted = case_sensitive(&["Json"]);
    assert_ne!(
        report
            .results
            .first()
            .and_then(|finding| finding.replacement.as_deref()),
        faulted,
        "the case-insensitive rule must find a replacement the exact comparison misses"
    );
    assert_eq!(
        comparable(&report),
        oracle(&commands, &[], PolicyMode::Deny),
        "the honest oracle must agree with the rule on this input"
    );
}

#[test]
fn dropping_a_finding_breaks_the_comparison() {
    // The property compares two sequences; if either side were constant every
    // case would pass. This control starts from a genuine agreement, then drops
    // one finding and shows the comparison notices.
    let commands = vec![command(
        &["widgets", "info"],
        vec![input("format", &["json"]), input("skip-confirmations", &[])],
    )];
    let report = check_vocabulary(&context(commands.clone(), Vec::new()), PolicyMode::Deny);
    let expected = oracle(&commands, &[], PolicyMode::Deny);

    assert_eq!(sorted(comparable(&report)), sorted(expected.clone()));
    let mut corrupted = comparable(&report);
    corrupted.pop();
    assert_ne!(
        sorted(corrupted),
        sorted(expected),
        "a dropped finding must break the comparison"
    );
}

/// Asserts that one witness reports the expected count and matches the oracle.
fn assert_witness(
    description: &str,
    commands: &[AgentCommand],
    exceptions: &[WireException],
    expected_count: usize,
) {
    let report = check_vocabulary(
        &context(commands.to_vec(), exceptions.to_vec()),
        PolicyMode::Deny,
    );
    assert_eq!(
        report.results.len(),
        expected_count,
        "the witness for `{description}` must report {expected_count} finding(s)"
    );
    assert_eq!(
        comparable(&report),
        oracle(commands, exceptions, PolicyMode::Deny),
        "the oracle must agree on the witness for `{description}`"
    );
}

#[test]
fn witnesses_cover_every_finding_class() {
    // A witness per emitted class, so the property's domain is stated rather
    // than assumed.
    assert_witness(
        "verb finding",
        &[command(&["tool", "info"], Vec::new())],
        &[],
        1,
    );
    assert_witness(
        "plain flag finding",
        &[command(&["tool"], vec![input("skip-confirmations", &[])])],
        &[],
        1,
    );
    assert_witness(
        "structured flag finding",
        &[command(&["tool"], vec![input("format", &["json"])])],
        &[],
        1,
    );
}

#[test]
fn a_global_exception_suppresses_only_the_name_it_covers() {
    // A global `verb` exception for `info` must leave the `ls` verb finding and
    // both flag findings alone. The witness table's global case has only the
    // excused command, and the monotonicity property compares counts, so
    // neither detects a matcher that suppressed everything once it saw one
    // global exception.
    let commands = vec![
        command(&["widgets", "info"], Vec::new()),
        command(
            &["widgets", "ls"],
            vec![input("format", &["json"]), input("skip-confirmations", &[])],
        ),
    ];
    let exceptions = vec![exception("verb", "info", None)];
    let report = check_vocabulary(
        &context(commands.clone(), exceptions.clone()),
        PolicyMode::Deny,
    );

    assert_eq!(
        report.results.len(),
        3,
        "only the excused `info` finding may disappear, got {:#?}",
        report.results
    );
    assert_eq!(
        comparable(&report),
        oracle(&commands, &exceptions, PolicyMode::Deny),
        "the oracle must agree on the global-exception witness"
    );
}

#[test]
fn witnesses_cover_every_exception_class() {
    assert_witness(
        "global exception suppression",
        &[command(&["tool", "info"], Vec::new())],
        &[exception("verb", "info", None)],
        0,
    );
    assert_witness(
        "scoped exception suppression on its own path",
        &[command(&["tool", "info"], Vec::new())],
        &[exception("verb", "info", Some("tool info"))],
        0,
    );
    assert_witness(
        "scoped exception on another path",
        &[command(&["tool", "info"], Vec::new())],
        &[exception("verb", "info", Some("other info"))],
        1,
    );
    assert_witness(
        "unknown-kind exception",
        &[command(&["tool", "info"], Vec::new())],
        &[exception("positional", "info", None)],
        1,
    );
}

#[test]
fn witnesses_cover_every_silent_class() {
    assert_witness(
        "domain value without a finding",
        &[command(&["tool"], vec![input("format", &["yaml"])])],
        &[],
        0,
    );
    assert_witness(
        "text value without a finding",
        &[command(&["tool"], vec![input("format", &["text"])])],
        &[],
        0,
    );
    assert_witness(
        "group named info",
        &[
            command(&["tool", "info"], Vec::new()),
            command(&["tool", "info", "status"], Vec::new()),
        ],
        &[],
        0,
    );
}
