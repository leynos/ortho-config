//! Faithful reductions of the three OrthoConfig-powered Cargo tools.
//!
//! Each keeps the entry shape the tool writes today, including every
//! expansion-changing variance point the census found, and drops the business
//! logic no candidate can remove. The pinned sources are
//! `cargo-orthohelp/src/cli/mod.rs` here, `crates/cargo-bdd/src/cli/invocation.rs`
//! in `leynos/rstest-bdd` at `7eebd8dc`, and `crates/cargo-theorem/src/cli.rs` in
//! `leynos/theoremc` at `2fed20d9`.
//!
//! Every candidate returns a different Rust type, so the reductions normalise
//! each parse to an [`Outcome`]: the values read back, the rendered usage lines,
//! or a clap error kind with its offending context value.

use crate::stand_in::{helper_wrapper, parser_wrapper};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use ortho_config::cargo::external_subcommand;

/// The version every shape pins. The live tools write a bare `version`, which
/// `clap` fills from the caller's `CARGO_PKG_VERSION`; a macro can only emit a
/// literal, so one literal is pinned on every side and the knob it costs is
/// variance v2 in the ADR.
pub(crate) const VERSION: &str = "1.2.3";

/// Which expansion a table row measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Candidate {
    /// The shape the tool ships today.
    Baseline,
    /// Candidate A: generated parser type under `#[ortho_config]`.
    A,
    /// Candidate B: generated helpers under `#[ortho_config]`.
    B,
    /// Candidate E: a library entry macro.
    E,
    /// Option F: clap's single-enum cookbook form.
    F,
}

/// What one parse produced, in a form every candidate can produce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Parsing succeeded, with the values the reduction read back.
    Parsed(Vec<(&'static str, String)>),
    /// Parsing stopped on a help request; carries the rendered usage lines.
    Help(String),
    /// Parsing stopped on a version request; carries the rendered text.
    Version(String),
    /// Parsing failed; carries the kind and the offending context value.
    Failed {
        /// `clap`'s error kind, as the enum names it.
        kind: String,
        /// The value at the injected-token position, when clap reports one.
        offending: Option<String>,
    },
}

impl Outcome {
    /// Build a parsed outcome from key/value pairs.
    pub(crate) fn parsed(pairs: Vec<(&'static str, String)>) -> Self {
        Self::Parsed(pairs)
    }

    /// Replace rendered binary names, so two spellings can be compared.
    pub(crate) fn canonicalised(&self, bin: &str) -> Self {
        match self {
            Self::Help(text) => Self::Help(text.replace(bin, "<BIN>")),
            Self::Version(text) => Self::Version(text.replace(bin, "<BIN>")),
            other => other.clone(),
        }
    }
}

/// Classify a `clap` error. Help and version are ordinary errors, so they are
/// separated first; the offending value proves the injected token caused the
/// rejection.
pub(crate) fn classify(error: &clap::Error) -> Outcome {
    use clap::error::{ContextKind, ContextValue, ErrorKind};

    let rendered = error.to_string();
    match error.kind() {
        ErrorKind::DisplayHelp => Outcome::Help(usage_lines(&rendered)),
        ErrorKind::DisplayVersion => Outcome::Version(rendered.trim().to_owned()),
        kind => Outcome::Failed {
            kind: format!("{kind:?}"),
            offending: [ContextKind::InvalidSubcommand, ContextKind::InvalidArg]
                .into_iter()
                .find_map(|candidate| match error.get(candidate) {
                    Some(ContextValue::String(value)) => Some(value.clone()),
                    _ => None,
                }),
        },
    }
}

/// Keep the rendered `Usage:` lines only; whole help screens drift across clap
/// patch releases, so only the dispatch-shape line is pinned.
pub(crate) fn usage_lines(rendered: &str) -> String {
    rendered
        .lines()
        .filter(|line| line.starts_with("Usage:"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Run one parse and convert the result to an [`Outcome`].
pub(crate) fn parse(
    command: clap::Command,
    argv: &[&str],
    read: impl FnOnce(&clap::ArgMatches) -> Outcome,
) -> Outcome {
    match command.try_get_matches_from(argv) {
        Ok(matches) => read(&matches),
        Err(error) => classify(&error),
    }
}

/// `cargo-orthohelp`: v1's `bin_name = "cargo"` spelling and the retained
/// `ArgMatches` the `--format` explicitness check needs.
pub(crate) mod orthohelp {
    use super::*;
    

    #[derive(Debug, Parser)]
    #[command(name = "cargo", bin_name = "cargo", version = VERSION)]
    struct Cli {
        #[command(subcommand)]
        command: CargoSubcommand,
    }

    #[derive(Debug, Subcommand)]
    enum CargoSubcommand {
        #[command(version = VERSION)]
        Orthohelp(Args),
    }

    /// The options `cargo orthohelp` accepts.
    #[derive(Debug, clap::Args, Clone, Default)]
    pub(crate) struct Args {
        #[arg(long)]
        package: Option<String>,
        #[arg(long, default_value = "ir")]
        format: String,
    }

    // Candidate A omits `root_version`, so v2 costs it the root `--version`.
    parser_wrapper! { A, ASub : Args; name = "orthohelp", bin = "cargo-orthohelp" }
    // Candidate E supplies v2's knob, which is why its root version matches.
    parser_wrapper! {
        E, ESub : Args; name = "orthohelp", bin = "cargo-orthohelp", root_version = VERSION
    }

    /// Option F: the single-enum rewrite of the same template.
    #[derive(Debug, Parser)]
    #[command(name = "cargo", bin_name = "cargo", version = VERSION)]
    enum CliF {
        #[command(name = "orthohelp", version = VERSION)]
        Orthohelp(Args),
    }

    /// The command one candidate parses with. Candidate B has no expansion:
    /// `Args` derives `clap::Args` only, so `Args::command()` does not resolve —
    /// a G1 failure the ADR records, not something to work around.
    pub(crate) fn command(candidate: Candidate) -> clap::Command {
        match candidate {
            Candidate::A => A::command(),
            Candidate::E => E::command(),
            Candidate::F => CliF::command(),
            Candidate::B | Candidate::Baseline => Cli::command(),
        }
    }

    /// Read the values back. Every candidate leaves the options in the inner
    /// matches, so one reader serves all of them.
    fn read(matches: &clap::ArgMatches) -> Outcome {
        let Some(inner) = matches.subcommand_matches("orthohelp") else {
            return Outcome::Failed {
                kind: "LostInjectedToken".to_owned(),
                offending: Some("orthohelp".to_owned()),
            };
        };
        let args = Args::from_arg_matches(inner).unwrap_or_default();
        let explicit = inner.value_source("format") == Some(clap::parser::ValueSource::CommandLine);
        Outcome::parsed(vec![
            ("package", args.package.unwrap_or_else(|| "none".to_owned())),
            ("format", args.format),
            ("explicit", explicit.to_string()),
        ])
    }

    /// Drive one candidate with an argv.
    pub(crate) fn run(candidate: Candidate, argv: &[&str]) -> Outcome {
        parse(command(candidate), argv, read)
    }

    /// Render the usage lines one candidate produces.
    pub(crate) fn help(candidate: Candidate) -> String {
        usage_lines(&command(candidate).render_help().to_string())
    }
}

/// `cargo-bdd`: v4's dual-form parsing. It is orthogonal to every candidate —
/// the generated type serves only the dispatched branch — so both branches are
/// kept to prove that.
pub(crate) mod bdd {
    use super::*;

    #[derive(Debug, Parser, Clone, Default)]
    #[command(name = "cargo-bdd")]
    pub(crate) struct Cli {
        #[command(subcommand)]
        command: Option<Commands>,
    }

    #[derive(Debug, Subcommand, Clone, PartialEq, Eq)]
    enum Commands {
        Steps {
            #[arg(long)]
            json: bool,
        },
        Unused,
    }

    parser_wrapper! { A, ASub : Cli, retained; name = "bdd", bin = "cargo-bdd" }
    parser_wrapper! { E, ESub : Cli; name = "bdd", bin = "cargo-bdd", root_version = VERSION }

    // The one consumer where candidate B type-checks: `Cli` derives
    // `clap::Parser`, which supplies `CommandFactory`.
    helper_wrapper! { for Cli; name = "bdd", bin = "cargo-bdd" }

    /// Option F: the single-enum rewrite, nested one level for the subcommands.
    #[derive(Debug, Parser)]
    #[command(name = "cargo", bin_name = "cargo-bdd", subcommand_required = true)]
    enum CliF {
        #[command(name = "bdd")]
        Bdd(Cli),
    }

    /// Report whether Cargo injected its `bdd` token.
    fn dispatched(argv: &[&str]) -> bool {
        argv.get(1).is_some_and(|argument| *argument == "bdd")
    }

    /// The command one candidate parses with.
    pub(crate) fn command(candidate: Candidate, argv: &[&str]) -> clap::Command {
        if dispatched(argv) {
            match candidate {
                Candidate::A => A::command(),
                Candidate::B => Cli::cargo_command(),
                Candidate::E => E::command(),
                Candidate::F => CliF::command(),
                Candidate::Baseline => external_subcommand("cargo-bdd", "bdd", Cli::command()),
            }
        } else {
            Cli::command()
        }
    }

    /// Read the values back from a successful parse.
    ///
    /// `clap`'s `subcommand_matches` panics in debug builds when the name is
    /// not a subcommand of the command that produced the matches, so this
    /// reader only asks for the inner matches on the commands that own the
    /// `bdd` subcommand. The flat parser's matches have no `bdd` subcommand
    /// and are read directly, which is also the documented direct form.
    fn read(argv: &[&str], matches: &clap::ArgMatches) -> Outcome {
        let flat = !dispatched(argv);
        let inner = if flat {
            matches
        } else {
            match matches.subcommand_matches("bdd") {
                Some(inner) => inner,
                None => {
                    return Outcome::Failed {
                        kind: "LostInjectedToken".to_owned(),
                        offending: Some("bdd".to_owned()),
                    };
                }
            }
        };
        report(argv, inner)
    }

    /// Report the values for the *inner* matches.
    ///
    /// Separated from [`read`] so a caller that has already unwrapped the
    /// wrapper can hand those matches straight back without asking for the
    /// `bdd` subcommand a second time, which `clap` rejects in debug builds
    /// when the name is not a subcommand of the layer that produced them.
    fn report(argv: &[&str], inner: &clap::ArgMatches) -> Outcome {
        let cli = Cli::from_arg_matches(inner).unwrap_or_default();
        let command = match &cli.command {
            Some(Commands::Steps { json }) => format!("steps(json={json})"),
            Some(Commands::Unused) => "unused".to_owned(),
            None => "none".to_owned(),
        };
        let form = if dispatched(argv) {
            "cargo-dispatched"
        } else {
            "direct"
        };
        Outcome::parsed(vec![("command", command), ("form", form.to_owned())])
    }

    /// Drive candidate A through `into_parts` and read the retained matches.
    ///
    /// Candidate A's distinguishing feature is that it keeps the inner
    /// `ArgMatches`, which `load_and_merge_with_matches` needs. This exercises
    /// that path and proves the retained matches describe the same parse as the
    /// plain reader, so the feature is not merely declared.
    ///
    /// Call only with a Cargo-dispatched argv: the flat form uses the flat
    /// parser and never builds a wrapper.
    pub(crate) fn run_retaining_matches(argv: &[&str]) -> Outcome {
        // Candidate A is a clap parser, so `CommandFactory` yields matches and
        // `FromArgMatches` yields the typed wrapper.
        let matches = match A::command().try_get_matches_from(argv) {
            Ok(matches) => matches,
            Err(error) => return classify(&error),
        };
        let wrapper = match <A as clap::FromArgMatches>::from_arg_matches(&matches) {
            Ok(wrapper) => wrapper,
            Err(error) => return classify(&error),
        };
        // `into_parts` hands back the wrapper's own inner matches; read the
        // values from *those* rather than from a second parse, so a wrapper that
        // discarded them would report the wrong outcome.
        let (_options, retained) = wrapper.into_parts(&matches);
        report(argv, retained)
    }

    /// Drive candidate B through its generated extraction helper.
    ///
    /// Candidate B replaces `cargo-bdd`'s hand-written `subcommand_matches` plus
    /// "lost token" error with the generated pair. This exercises the generated
    /// helper, so the code the candidate actually emits is measured rather than
    /// the baseline's equivalent.
    pub(crate) fn run_with_generated_extraction(argv: &[&str]) -> Outcome {
        let wrapped = match Cli::cargo_command().try_get_matches_from(argv) {
            Ok(matches) => matches,
            Err(error) => return classify(&error),
        };
        match Cli::cargo_matches(&wrapped) {
            Ok(inner) => report(argv, inner),
            Err(message) => Outcome::Failed {
                kind: "LostInjectedToken".to_owned(),
                offending: Some(message),
            },
        }
    }

    /// Drive one candidate with an argv.
    pub(crate) fn run(candidate: Candidate, argv: &[&str]) -> Outcome {
        parse(command(candidate, argv), argv, |matches| read(argv, matches))
    }

    /// Drive the *flat* parser with the same argv, leaving the token at
    /// `argv[1]` — which is what makes the control meaningful.
    pub(crate) fn flat(argv: &[&str]) -> Outcome {
        parse(Cli::command(), argv, |matches| read(argv, matches))
    }
}

/// `cargo-theorem`: v1 (`bin_name = "cargo"`), v2 (`version` on both levels), v3
/// (the wrapper enum's `OrthoConfigSubcommandDocs` derive) and v7
/// (`subcommand_required`). v5, localized parsing, is orthogonal:
/// `parse_localized_command` wraps the same `clap` parse.
pub(crate) mod theorem {
    use super::*;
    use ortho_config::OrthoConfigSubcommandDocs;
    use ortho_config::docs::{DocMetadata, OrthoConfigDocs};

    #[derive(Debug, clap::Args)]
    pub(crate) struct TheoremArgs {
        #[arg(long, global = true, value_name = "NAME")]
        profile: Option<String>,
        #[command(subcommand)]
        command: Commands,
    }

    impl Default for TheoremArgs {
        /// A default used only when a parse unexpectedly omits the subcommand.
        ///
        /// `subcommand_required` makes that unreachable in practice, but the
        /// prototype's reader needs a fallback rather than a panic so a broken
        /// row reports the default instead of aborting the whole binary.
        fn default() -> Self {
            Self {
                profile: None,
                command: Commands::Context(ContextArgs::default()),
            }
        }
    }

    impl OrthoConfigDocs for TheoremArgs {
        fn get_doc_metadata() -> DocMetadata {
            unreachable!("the prototype measures the bound, never the metadata")
        }
    }

    // v3's extra derive is what stops option F collapsing `cargo-theorem` to a
    // single enum: a `clap::Parser` enum cannot carry it.

    #[derive(Debug, Clone, Subcommand, OrthoConfigSubcommandDocs)]
    pub(crate) enum Commands {
        Context(ContextArgs),
    }

    /// Arguments for the read-only context command.
    ///
    /// The real tool derives `OrthoConfig` here, which is what supplies the
    /// `OrthoConfigDocs` implementation `Commands`' derive delegates to. The
    /// prototype keeps that derive so the shape stays faithful, giving it a
    /// private prefix so no host variable can reach it.
    #[derive(Debug, Clone, Default, clap::Args, serde::Deserialize, ortho_config::OrthoConfig)]
    #[ortho_config(prefix = "PROTO_THEOREM_CONTEXT_")]
    pub(crate) struct ContextArgs {
        #[arg(long, required = true)]
        #[serde(skip)]
        json: bool,
    }

    #[derive(Debug, Parser)]
    #[command(name = "cargo", bin_name = "cargo", version = VERSION, subcommand_required = true)]
    struct CargoEntry {
        #[command(subcommand)]
        command: CargoCommand,
    }

    #[derive(Debug, Subcommand, OrthoConfigSubcommandDocs)]
    pub(crate) enum CargoCommand {
        #[command(name = "theorem", version = VERSION)]
        Theorem(TheoremArgs),
    }

    parser_wrapper! { A, ASub : TheoremArgs; name = "theorem", bin = "cargo-theorem" }
    parser_wrapper! {
        E, ESub : TheoremArgs; name = "theorem", bin = "cargo-theorem", root_version = VERSION
    }

    /// Option F: the same two-level wrapper, keeping v3's derive.
    #[derive(Debug, Parser)]
    #[command(name = "cargo", bin_name = "cargo", version = VERSION, subcommand_required = true)]
    struct CargoEntryF {
        #[command(subcommand)]
        command: CargoCommand,
    }

    /// The command one candidate parses with.
    pub(crate) fn command(candidate: Candidate) -> clap::Command {
        match candidate {
            Candidate::A => A::command(),
            Candidate::E => E::command(),
            Candidate::F => CargoEntryF::command(),
            // Candidate B needs `TheoremArgs: CommandFactory`, which it does
            // not derive; that is a G1 failure, not a substitution.
            Candidate::B | Candidate::Baseline => CargoEntry::command(),
        }
    }

    /// Read the values back from a successful parse.
    fn read(matches: &clap::ArgMatches) -> Outcome {
        let Some(inner) = matches.subcommand_matches("theorem") else {
            return Outcome::Failed {
                kind: "LostInjectedToken".to_owned(),
                offending: Some("theorem".to_owned()),
            };
        };
        let args = TheoremArgs::from_arg_matches(inner).unwrap_or_default();
        let json = match &args.command {
            Commands::Context(context) => context.json,
        };
        Outcome::parsed(vec![
            ("json", json.to_string()),
            ("profile", args.profile.unwrap_or_else(|| "none".to_owned())),
        ])
    }

    /// Drive one candidate with an argv.
    pub(crate) fn run(candidate: Candidate, argv: &[&str]) -> Outcome {
        parse(command(candidate), argv, read)
    }
}
