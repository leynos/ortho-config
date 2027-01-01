//! Positive context witnesses for every stable policy rule identifier.

use ortho_config::agent_context::{OutputContract, StdoutPurpose};
use ortho_config::{InteractionMode, MutationEffect};

use crate::policy::config::rule_levels::{
    BEHAVIOUR_BYPASS_UNKNOWN, BEHAVIOUR_DESTRUCTIVE_BYPASS, BEHAVIOUR_PROMPT_BYPASS,
    BEHAVIOUR_UNDECLARED, CONFIG_DUPLICATE_EXCEPTION, CONFIG_MALFORMED_EXCEPTION,
    CONFIG_REDUNDANT_EXCEPTION, GLOBAL_OPTIONS_NEAR_MISS, GLOBAL_OPTIONS_VALUE,
    OUTPUT_JSON_MISSING, VOCABULARY_NONCANONICAL_FLAG, VOCABULARY_NONCANONICAL_VERB,
};
use crate::policy::{
    ExceptionKind, PolicyConfig, PolicyException, PolicyInputs, PolicyMode, PolicyReport,
    evaluate::evaluate,
    rules::{
        behaviour::check_behaviour,
        global_options::check_global_options,
        output::check_output,
        tests::{command, context_with, input},
        vocabulary::check_vocabulary,
    },
};

/// The evaluator and compiled input for one rule identifier witness.
pub(super) enum Witness {
    /// Configuration-sanity evaluator.
    Config(PolicyConfig),
    /// Behaviour rule group.
    Behaviour(ortho_config::AgentContext),
    /// Structured-output rule group.
    Output(ortho_config::AgentContext),
    /// Vocabulary rule group.
    Vocabulary(ortho_config::AgentContext),
    /// Global-option rule group.
    GlobalOptions(ortho_config::AgentContext),
}

impl Witness {
    /// Runs the witness's evaluator with the supplied mode and inputs.
    pub(super) fn evaluate(&self, mode: PolicyMode, inputs: &PolicyInputs) -> PolicyReport {
        match self {
            Self::Config(config) => {
                let mut configured = config.clone();
                configured.mode = mode;
                evaluate(&configured, inputs)
            }
            Self::Behaviour(context) => check_behaviour(context, mode, inputs),
            Self::Output(context) => check_output(context, mode, inputs),
            Self::Vocabulary(context) => check_vocabulary(context, mode, inputs),
            Self::GlobalOptions(context) => check_global_options(context, mode, inputs),
        }
    }
}

/// Builds the positive witness for one exact rule identifier.
pub(super) fn witness_for(rule_id: &str) -> Witness {
    match rule_id {
        CONFIG_MALFORMED_EXCEPTION | CONFIG_REDUNDANT_EXCEPTION | CONFIG_DUPLICATE_EXCEPTION => {
            config_witness(rule_id)
        }
        BEHAVIOUR_DESTRUCTIVE_BYPASS
        | BEHAVIOUR_PROMPT_BYPASS
        | BEHAVIOUR_BYPASS_UNKNOWN
        | BEHAVIOUR_UNDECLARED => behaviour_witness(rule_id),
        OUTPUT_JSON_MISSING => output_json_missing_witness(),
        VOCABULARY_NONCANONICAL_VERB | VOCABULARY_NONCANONICAL_FLAG => vocabulary_witness(rule_id),
        GLOBAL_OPTIONS_NEAR_MISS | GLOBAL_OPTIONS_VALUE => global_option_witness(rule_id),
        other => panic!("no witness registered for rule {other}"),
    }
}

/// Witness for a configuration-sanity rule.
fn config_witness(rule_id: &str) -> Witness {
    match rule_id {
        CONFIG_MALFORMED_EXCEPTION => Witness::Config(config_with(&[(ExceptionKind::Verb, "")])),
        CONFIG_REDUNDANT_EXCEPTION => Witness::Config(config_with(&[(ExceptionKind::Verb, "get")])),
        CONFIG_DUPLICATE_EXCEPTION => Witness::Config(config_with(&[
            (ExceptionKind::Verb, "fetch"),
            (ExceptionKind::Verb, "fetch"),
        ])),
        other => panic!("no configuration witness registered for rule {other}"),
    }
}

/// Witness for a behaviour rule.
fn behaviour_witness(rule_id: &str) -> Witness {
    match rule_id {
        BEHAVIOUR_DESTRUCTIVE_BYPASS => Witness::Behaviour(context_with(command(
            &["demo", "delete"],
            InteractionMode::Interactive,
            MutationEffect::Delete,
        ))),
        BEHAVIOUR_PROMPT_BYPASS => Witness::Behaviour(context_with(command(
            &["demo", "prompt"],
            InteractionMode::Interactive,
            MutationEffect::ReadOnly,
        ))),
        BEHAVIOUR_BYPASS_UNKNOWN => {
            let mut cmd = read_only_command(&["demo", "guarded"]);
            cmd.bypass_flag = Some("--force".to_owned());
            Witness::Behaviour(context_with(cmd))
        }
        BEHAVIOUR_UNDECLARED => Witness::Behaviour(context_with(command(
            &["demo", "legacy"],
            InteractionMode::Unknown,
            MutationEffect::Unknown,
        ))),
        other => panic!("no behaviour witness registered for rule {other}"),
    }
}

/// Witness for the structured-output rule.
fn output_json_missing_witness() -> Witness {
    let mut cmd = read_only_command(&["demo", "data"]);
    cmd.output = Some(OutputContract {
        stdout: Some(StdoutPurpose::Data),
        ..OutputContract::default()
    });
    Witness::Output(context_with(cmd))
}

/// Witness for a vocabulary rule.
fn vocabulary_witness(rule_id: &str) -> Witness {
    match rule_id {
        VOCABULARY_NONCANONICAL_VERB => {
            Witness::Vocabulary(context_with(read_only_command(&["demo", "ls"])))
        }
        VOCABULARY_NONCANONICAL_FLAG => {
            let mut cmd = read_only_command(&["demo", "export"]);
            let mut format = input("format", "string");
            format.enum_values = vec!["json".to_owned(), "yaml".to_owned()];
            cmd.inputs.push(format);
            Witness::Vocabulary(context_with(cmd))
        }
        other => panic!("no vocabulary witness registered for rule {other}"),
    }
}

/// Witness for a global-option rule.
fn global_option_witness(rule_id: &str) -> Witness {
    let input_name = match rule_id {
        GLOBAL_OPTIONS_NEAR_MISS => "no-emoji",
        GLOBAL_OPTIONS_VALUE => "progress",
        other => panic!("no global-option witness registered for rule {other}"),
    };
    let mut cmd = read_only_command(&["demo"]);
    cmd.inputs.push(input(input_name, "bool"));
    Witness::GlobalOptions(context_with(cmd))
}

/// Builds a minimal non-interactive read-only command for one path.
fn read_only_command(path: &[&str]) -> ortho_config::AgentCommand {
    command(
        path,
        InteractionMode::NonInteractive,
        MutationEffect::ReadOnly,
    )
}

fn config_with(entries: &[(ExceptionKind, &str)]) -> PolicyConfig {
    PolicyConfig {
        mode: PolicyMode::Warn,
        exceptions: entries
            .iter()
            .map(|(kind, name)| PolicyException {
                kind: *kind,
                name: (*name).to_owned(),
                reason: "witness".to_owned(),
                command_path: None,
            })
            .collect(),
    }
}
