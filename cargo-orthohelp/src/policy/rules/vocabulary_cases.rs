//! Situations the vocabulary table names, with their command surfaces.
//!
//! Kept beside the assertions rather than inside them so each row of the table
//! reads as one name and the expected findings are stated in one place.

use ortho_config::agent_context::PolicyException as WireException;
use ortho_config::{AgentCommand, AgentContext, AgentInput, InteractionMode, MutationEffect};

use super::tests::command;

/// One way a command surface can be off policy, or deliberately not.
#[derive(Debug, Clone, Copy)]
pub(super) enum Situation {
    /// A leaf command named `info`.
    VerbInfo,
    /// A leaf command named `ls`.
    VerbLs,
    /// A `--format` declaring `json` beside a domain value.
    FormatJson,
    /// A `--format` declaring the capitalized `Json`.
    FormatJsonTitle,
    /// A `--format` declaring the upper-case `JSON`.
    FormatJsonUpper,
    /// An `--output` declaring `json`.
    OutputJson,
    /// A `--skip-confirmations` boolean.
    SkipConfirmations,
    /// A `--format` declaring only `text`.
    FormatText,
    /// An `--output` declaring only `text`.
    OutputText,
    /// A `--format` long name that keeps its own leading dashes.
    FormatPrefixed,
    /// A `--format json` excused by a `-format` exception.
    ExceptionBareDash,
    /// A `--format json` excused by a `---format` exception.
    ExceptionTripleDash,
    /// A scoped exception naming a different command.
    ExceptionOtherPath,
    /// An exception whose wire kind this crate does not know.
    ExceptionUnknownKind,
    /// A root command named `ls`.
    RootLs,
    /// A root command declaring `--format json`.
    RootFormatJson,
    /// A group named `info` whose leaf is named `status`.
    GroupInfo,
    /// A `--format` with no declared values.
    FreeFormFormat,
    /// An `--output` declared as a path.
    PathTypedOutput,
    /// A positional input named `format`.
    PositionalFormat,
    /// A `--format` typed with an unannotated custom type.
    UnannotatedCustomType,
    /// A `--json` boolean.
    BooleanJson,
    /// One command tripping both rules and two flag spellings.
    VerbAndFlagOrder,
    /// A group named `ls` whose leaf is named `status`.
    GroupLs,
}

/// The command surface and exceptions one situation describes.
pub(super) struct Scenario {
    /// Commands in declaration order.
    commands: Vec<AgentCommand>,
    /// Agent-context exceptions.
    exceptions: Vec<WireException>,
}

/// An expected `(rule_id, code, path, replacement)` row.
pub(super) type Expected = (
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
);

/// Builds an option input with the supplied long name and declared values.
pub(super) fn option(long: &str, values: &[&str]) -> AgentInput {
    AgentInput {
        name: long.trim_start_matches('-').to_owned(),
        long: Some(long.to_owned()),
        value_type: None,
        required: false,
        default: None,
        enum_values: values.iter().map(|value| (*value).to_owned()).collect(),
        positional: None,
        value_name: None,
        short: None,
        last: false,
    }
}

/// Builds an option input with an explicit value type and no declared values.
fn typed(long: Option<&str>, value_type: &str) -> AgentInput {
    AgentInput {
        name: "format".to_owned(),
        long: long.map(str::to_owned),
        value_type: Some(value_type.to_owned()),
        required: false,
        default: None,
        enum_values: Vec::new(),
        positional: None,
        value_name: None,
        short: None,
        last: false,
    }
}

/// Builds a command with the supplied inputs.
pub(super) fn cmd(path: &[&str], inputs: Vec<AgentInput>) -> AgentCommand {
    AgentCommand {
        inputs,
        ..command(
            path,
            InteractionMode::NonInteractive,
            MutationEffect::ReadOnly,
        )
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

/// Builds an empty scenario for the arms that need no exceptions.
fn empty() -> Scenario {
    Scenario {
        commands: Vec::new(),
        exceptions: Vec::new(),
    }
}

/// Builds the one-command scenario a value-sensitive flag situation needs.
fn export_with(input: AgentInput) -> Scenario {
    Scenario {
        commands: vec![cmd(&["widgets", "export"], vec![input])],
        ..empty()
    }
}

/// Builds the commands and exceptions for one situation.
fn scenario(situation: Situation) -> Scenario {
    exception_scenario(situation).unwrap_or_else(|| plain_scenario(situation))
}

/// Builds the scenarios whose point is an exception.
fn exception_scenario(situation: Situation) -> Option<Scenario> {
    let scenario = match situation {
        Situation::ExceptionBareDash => Scenario {
            exceptions: vec![exception("flag", "-format", Some("widgets export"))],
            ..export_with(option("format", &["json"]))
        },
        Situation::ExceptionTripleDash => Scenario {
            exceptions: vec![exception("flag", "---format", None)],
            ..export_with(option("format", &["json"]))
        },
        Situation::ExceptionOtherPath => Scenario {
            exceptions: vec![exception("flag", "format", Some("widgets export"))],
            commands: vec![cmd(
                &["gadgets", "export"],
                vec![option("format", &["json"])],
            )],
        },
        Situation::ExceptionUnknownKind => Scenario {
            exceptions: vec![exception("positional", "format", None)],
            ..export_with(option("format", &["json"]))
        },
        _ => return None,
    };
    Some(scenario)
}

/// Builds every scenario that is not about an exception.
fn plain_scenario(situation: Situation) -> Scenario {
    match situation {
        Situation::VerbInfo => Scenario {
            commands: vec![cmd(&["widgets", "info"], Vec::new())],
            ..empty()
        },
        Situation::VerbLs => Scenario {
            commands: vec![cmd(&["widgets", "ls"], Vec::new())],
            ..empty()
        },
        Situation::FormatJson => export_with(option("format", &["json", "yaml"])),
        Situation::FormatJsonTitle => export_with(option("format", &["Json"])),
        Situation::FormatJsonUpper => export_with(option("format", &["JSON"])),
        Situation::OutputJson => export_with(option("output", &["json"])),
        Situation::SkipConfirmations => export_with(option("skip-confirmations", &[])),
        Situation::FormatText => export_with(option("format", &["text"])),
        Situation::OutputText => export_with(option("output", &["text"])),
        Situation::FormatPrefixed => export_with(option("--format", &["json"])),
        Situation::RootLs => Scenario {
            commands: vec![cmd(&["ls"], Vec::new())],
            ..empty()
        },
        Situation::RootFormatJson => Scenario {
            commands: vec![cmd(&["tool"], vec![option("format", &["json"])])],
            ..empty()
        },
        Situation::GroupInfo => Scenario {
            commands: vec![
                cmd(&["tool", "info"], Vec::new()),
                cmd(&["tool", "info", "status"], Vec::new()),
            ],
            ..empty()
        },
        Situation::GroupLs => Scenario {
            commands: vec![
                cmd(&["tool", "ls"], Vec::new()),
                cmd(&["tool", "ls", "status"], Vec::new()),
            ],
            ..empty()
        },
        Situation::FreeFormFormat => export_with(option("format", &[])),
        Situation::PathTypedOutput => export_with(typed(Some("output"), "path")),
        Situation::PositionalFormat => export_with(typed(None, "string")),
        Situation::UnannotatedCustomType => export_with(typed(Some("format"), "Format")),
        Situation::BooleanJson => export_with(option("json", &[])),
        Situation::VerbAndFlagOrder => Scenario {
            commands: vec![cmd(
                &["widgets", "info"],
                vec![
                    option("skip-confirmations", &[]),
                    option("format", &["json"]),
                ],
            )],
            ..empty()
        },
        // Every exception situation is handled before this function is called.
        Situation::ExceptionBareDash
        | Situation::ExceptionTripleDash
        | Situation::ExceptionOtherPath
        | Situation::ExceptionUnknownKind => empty(),
    }
}

/// Builds the context one situation describes.
pub(super) fn context(situation: Situation) -> AgentContext {
    let Scenario {
        commands,
        exceptions,
    } = scenario(situation);
    let mut context = AgentContext::new("fixture");
    context.commands = commands;
    context.policy.exceptions = exceptions;
    context
}

/// Owns every expectation so a case cannot silently change its row list.
pub(super) fn expected(situation: Situation) -> Vec<Expected> {
    let verb = (
        "agent-native.vocabulary.noncanonical-verb",
        "noncanonical_verb",
    );
    let flag = (
        "agent-native.vocabulary.noncanonical-flag",
        "noncanonical_flag",
    );
    match situation {
        Situation::VerbInfo => vec![(verb.0, verb.1, "widgets info", Some("get"))],
        Situation::VerbLs => vec![(verb.0, verb.1, "widgets ls", Some("list"))],
        Situation::FormatJson
        | Situation::FormatJsonTitle
        | Situation::FormatJsonUpper
        | Situation::FormatPrefixed
        | Situation::RootFormatJson => {
            vec![(flag.0, flag.1, path_for(situation), Some("--json"))]
        }
        Situation::OutputJson => vec![(flag.0, flag.1, "widgets export", Some("--json"))],
        Situation::SkipConfirmations => {
            vec![(flag.0, flag.1, "widgets export", Some("--force"))]
        }
        Situation::ExceptionOtherPath => {
            vec![(flag.0, flag.1, "gadgets export", Some("--json"))]
        }
        Situation::ExceptionUnknownKind => {
            vec![(flag.0, flag.1, "widgets export", Some("--json"))]
        }
        Situation::VerbAndFlagOrder => vec![
            (verb.0, verb.1, "widgets info", Some("get")),
            (flag.0, flag.1, "widgets info", Some("--force")),
            (flag.0, flag.1, "widgets info", Some("--json")),
        ],
        Situation::FormatText
        | Situation::OutputText
        | Situation::ExceptionBareDash
        | Situation::ExceptionTripleDash
        | Situation::RootLs
        | Situation::GroupInfo
        | Situation::GroupLs
        | Situation::FreeFormFormat
        | Situation::PathTypedOutput
        | Situation::PositionalFormat
        | Situation::UnannotatedCustomType
        | Situation::BooleanJson => Vec::new(),
    }
}

/// Returns the command path an expectation names for a shared row group.
const fn path_for(situation: Situation) -> &'static str {
    match situation {
        Situation::RootFormatJson => "tool",
        _ => "widgets export",
    }
}
