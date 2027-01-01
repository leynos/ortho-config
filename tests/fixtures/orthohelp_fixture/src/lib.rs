//! Fixture crate for `cargo-orthohelp` integration tests.
//!
//! Provides a comprehensive configuration struct for testing man page generation
//! with various field types, environment variables, file keys, and enums.

use clap::{Parser, Subcommand, ValueEnum};
use ortho_config::{OrthoConfig, OrthoConfigSubcommandDocs};
use serde::{Deserialize, Serialize};

pub mod global_options;

pub mod redaction;

pub mod vocabulary;

pub use global_options::GlobalOptionsFixtureConfig;

/// Log level for the fixture service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize, ValueEnum)]
pub enum LogLevel {
    /// Debug logging.
    Debug,
    /// Informational logging (default).
    #[default]
    Info,
    /// Warning logging.
    Warn,
    /// Error logging only.
    Error,
}

/// Minimal flat configuration schema for simple agent-context golden tests.
#[derive(Debug, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "SIMPLE_FIXTURE")]
pub struct SimpleFixtureConfig {
    /// Endpoint host used by the simple fixture.
    #[ortho_config(default = String::from("localhost"))]
    pub host: String,

    /// Retry count for simple fixture requests.
    #[ortho_config(default = 3)]
    pub retries: u8,

    /// Run without applying changes.
    #[ortho_config(default = false)]
    pub is_dry_run: bool,
}

/// Configuration schema for IR and man page generation tests.
///
/// This struct exercises various `OrthoConfig` features:
/// - CLI flags with short and long forms
/// - Environment variable mappings
/// - File configuration keys
/// - Enum types with possible values
/// - Default values
/// - Required and optional fields
#[derive(Debug, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(
    prefix = "FIXTURE",
    windows(
        module_name = "FixtureHelp",
        export_aliases = ["fixture-help"],
        include_common_parameters = true,
        split_subcommands = false
    )
)]
pub struct FixtureConfig {
    /// Port used by the fixture service.
    #[ortho_config(default = 8080, cli_short = 'p', file(key_path = "server.port"))]
    pub port: u16,

    /// Hostname to bind the service to.
    #[ortho_config(default = String::from("localhost"), env(name = "FIXTURE_HOST"))]
    pub host: String,

    /// Log level for the service.
    #[ortho_config(default = LogLevel::Info, value(type = "enum(Debug, Info, Warn, Error)"))]
    pub log_level: LogLevel,

    /// Enable verbose output.
    #[ortho_config(default = false, cli_short = 'v')]
    pub is_verbose: bool,

    /// Configuration file path.
    pub config_path: Option<String>,

    /// Number of worker threads.
    #[ortho_config(default = 4)]
    pub workers: u32,

    /// Request timeout in seconds.
    #[ortho_config(default = 30)]
    pub timeout: u64,

    /// Enables the legacy processing mode.
    #[ortho_config(
        default = false,
        deprecated(note_id = "fixture.fields.is_legacy_mode.deprecated")
    )]
    pub is_legacy_mode: bool,
}

/// Nested command-tree fixture for end-to-end bridge smoke tests.
#[derive(Debug, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(
    prefix = "NESTED_FIXTURE",
    windows(
        module_name = "NestedFixture",
        include_common_parameters = true,
        split_subcommands = true
    )
)]
pub struct NestedFixtureConfig {
    /// Global configuration value shared by nested fixture commands.
    #[ortho_config(default = String::from("workspace"))]
    pub global: String,

    /// Selected nested fixture command.
    #[serde(skip)]
    #[command(subcommand)]
    pub command: NestedFixtureCommand,
}

impl Default for NestedFixtureConfig {
    fn default() -> Self {
        Self {
            global: String::from("workspace"),
            command: NestedFixtureCommand::default(),
        }
    }
}

/// Top-level commands for [`NestedFixtureConfig`].
#[derive(Debug, Clone, PartialEq, Eq, Subcommand, OrthoConfigSubcommandDocs)]
pub enum NestedFixtureCommand {
    /// Greets a named recipient.
    #[command(name = "greet")]
    Greet(NestedGreetCommand),
    /// Prints version information.
    #[command(name = "version")]
    Version(NestedVersionCommand),
    /// Administers fixture state.
    #[command(name = "admin")]
    Admin(NestedAdminCommand),
}

impl Default for NestedFixtureCommand {
    fn default() -> Self {
        Self::Greet(NestedGreetCommand::default())
    }
}

/// Options for the nested fixture greet command.
///
/// Declares both renderers so the end-to-end scenarios can observe a real
/// dual declaration: human support with presentation policies, machine support
/// with a structured stream, and an output field classified non-localized so a
/// change of human language cannot be mistaken for a protocol rename.
///
/// The command also declares a full `output(...)` block, because the
/// structured-output contract is only observable end to end when a fixture
/// declares a capability an agent could act on.
///
/// Both records declare every policy leaf, because a leaf that code generation
/// silently drops is invisible to a test whose fixture never declares it. The
/// four toggle leaves share a three-variant vocabulary, so one pair repeats
/// within each record; the repeated pair differs between the records
/// (`colour`/`pager` here, `colour`/`progress` on the machine record), so a
/// swap of any toggle pair is visible in at least one of them.
#[allow(
    clippy::allow_attributes,
    clippy::duplicated_attributes,
    reason = "Clippy before 1.101 keys repeated non-string derive-helper members by name, while newer Clippy only checks lint-level attributes; an expectation would be unfulfilled on newer toolchains"
)]
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(
    prefix = "NESTED_FIXTURE",
    behaviour(interaction = "non_interactive", mutation = "read_only"),
    renderer(
        human(
            supported = true,
            tty = "adapts",
            closed_stdin = "eof",
            colour = "auto",
            emoji = "never",
            progress = "always",
            pager = "auto",
            width = "terminal",
            accessibility = "text_equivalent",
            plain = "available",
            stdout = "text",
            stderr = "mixed",
            progress_inheritance = "allowed",
            subprocess_inheritance = "forbidden",
            field("message", localization = "localized"),
            field("error_code", localization = "non_localized")
        ),
        machine(
            supported = true,
            tty = "independent",
            closed_stdin = "error",
            colour = "never",
            emoji = "auto",
            progress = "never",
            pager = "always",
            width = "unbounded",
            accessibility = "unspecified",
            plain = "always",
            stdout = "structured",
            stderr = "none",
            progress_inheritance = "forbidden",
            subprocess_inheritance = "allowed",
            field("error_code", localization = "non_localized")
        )
    ),
    output(
        supports_json = true,
        stdout = "data",
        stderr_diagnostics = true,
        exit_class(name = "success", meaning = "The greeting was printed"),
        exit_class(name = "usage", meaning = "The invocation was invalid"),
        exit_class(
            name = "external_tool_failure",
            meaning = "A tool the greeting depends on failed"
        ),
        exit_code(code = 5, class = "external_tool_failure"),
        exit_code(code = 0, class = "success"),
        exit_code(code = 2, class = "usage")
    )
)]
pub struct NestedGreetCommand {
    /// Recipient to greet.
    #[ortho_config(default = String::from("World"))]
    pub recipient: String,
    /// Adds an exclamation mark to the greeting.
    #[ortho_config(default = false)]
    pub is_excited: bool,
}

/// Empty command proving leaf commands without options survive the bridge.
///
/// Deliberately declares neither a `renderer(...)` nor an `output(...)` group:
/// it is the undeclared child the scenarios assert keeps the legacy support
/// defaults and makes no presentation or structured-output claim.
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "NESTED_FIXTURE")]
pub struct NestedVersionCommand {}

/// Options for the nested fixture admin command.
#[derive(Debug, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(
    prefix = "NESTED_FIXTURE",
    windows(
        module_name = "NestedFixtureAdmin",
        include_common_parameters = false,
        split_subcommands = true
    )
)]
pub struct NestedAdminCommand {
    /// Scope to administer.
    #[ortho_config(default = String::from("local"))]
    pub scope: String,

    /// Selected admin operation.
    #[serde(skip)]
    #[command(subcommand)]
    pub command: NestedAdminSubcommand,
}

impl Default for NestedAdminCommand {
    fn default() -> Self {
        Self {
            scope: String::from("local"),
            command: NestedAdminSubcommand::default(),
        }
    }
}

/// Nested admin operations for [`NestedAdminCommand`].
#[derive(Debug, Clone, PartialEq, Eq, Subcommand, OrthoConfigSubcommandDocs)]
pub enum NestedAdminSubcommand {
    /// Audits fixture state.
    #[command(name = "audit")]
    Audit(NestedAuditCommand),
    /// Grants access to a principal.
    #[command(name = "grant-access")]
    GrantAccess(NestedGrantAccessCommand),
    /// Permanently deletes a principal's records.
    #[command(name = "purge")]
    Purge(NestedPurgeCommand),
    /// Removes expired records under an explicit policy.
    #[command(name = "prune")]
    Prune(NestedPruneCommand),
}

impl Default for NestedAdminSubcommand {
    fn default() -> Self {
        Self::Audit(NestedAuditCommand::default())
    }
}

/// Options for the nested fixture audit command.
///
/// Declares an explicit structured-output refusal. `version` declares nothing,
/// so the pair is what proves an author's `false` reaches an agent while an
/// author's silence stays silence.
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(
    prefix = "NESTED_FIXTURE",
    output(supports_json = false, stdout = "summary")
)]
pub struct NestedAuditCommand {
    /// Reports intended audit actions without applying them.
    #[ortho_config(default = false)]
    pub is_dry_run: bool,
}

/// Options for the nested fixture grant-access command.
///
/// Declared `submit` so the end-to-end attribute → IR → agent-context path
/// covers a boundary that is neither read-only, write, nor delete: the fixture
/// is the only place the full pipeline runs, so the rarest accepted value
/// belongs here rather than only in unit-level tables.
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(
    prefix = "NESTED_FIXTURE",
    behaviour(mutation = "submit"),
    output(
        exit_class(
            name = "authorization_failure",
            meaning = "The principal was not authorized"
        ),
        exit_class(
            name = "partial_grant",
            meaning = "Only some requested permissions were granted"
        ),
        exit_code(code = 5, class = "authorization_failure")
    )
)]
pub struct NestedGrantAccessCommand {
    /// Principal receiving access.
    pub principal: Option<String>,
}

/// Options for the nested fixture purge command.
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(
    prefix = "NESTED_FIXTURE",
    behaviour(interaction = "interactive", mutation = "delete", bypass = "--force")
)]
pub struct NestedPurgeCommand {
    /// Confirms the destructive purge without an interactive prompt.
    #[arg(long)]
    pub force: bool,
    /// Target of the destructive purge.
    pub target: Option<String>,
}

/// Options for the nested fixture prune command.
#[derive(Debug, Default, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "NESTED_FIXTURE", behaviour(mutation = "delete"))]
pub struct NestedPruneCommand {
    /// Expiry threshold interpreted as a number of days.
    #[ortho_config(default = 30)]
    pub older_than_days: u32,
}

/// Profile-enabled configuration schema for the profile agent-context golden.
///
/// Opts into `#[ortho_config(profiles)]` so the bridge emits a supported
/// `ProfilesDeclaration` with the selection contract.
#[derive(Debug, Clone, PartialEq, Eq, Parser, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "PROFILE_FIXTURE", profiles)]
pub struct ProfileFixtureConfig {
    /// Endpoint host used by the profile fixture.
    #[ortho_config(default = String::from("localhost"))]
    pub host: String,

    /// Retry count for profile fixture requests.
    #[ortho_config(default = 3)]
    pub retries: u8,
}
