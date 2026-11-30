//! Compact machine-readable command context for agent-native CLIs.
//!
//! These types describe invocation contracts for tools that want to expose a
//! small JSON surface to automation. They intentionally sit beside the
//! localized documentation IR instead of replacing it.

use serde::{Deserialize, Serialize};

#[cfg(feature = "serde_json")]
#[cfg_attr(docsrs, doc(cfg(feature = "serde_json")))]
pub mod json;

/// Current agent-context schema version.
pub const ORTHO_AGENT_CONTEXT_SCHEMA_VERSION: &str = "1";

/// Canonical suffix used for agent-context document kinds.
pub const AGENT_CONTEXT_KIND_SUFFIX: &str = "agent_context";

/// Builds the stable agent-context `kind` discriminator for a package.
///
/// # Examples
///
/// ```rust
/// assert_eq!(
///     ortho_config::agent_context_kind("example-cli"),
///     "example-cli.agent_context"
/// );
/// ```
#[must_use]
pub fn agent_context_kind(package: &str) -> String {
    format!("{package}.{AGENT_CONTEXT_KIND_SUFFIX}")
}

mod profiles;

mod skill_manifests;

pub use profiles::{ProfileFieldRedaction, ProfileSelectionContract, ProfilesDeclaration};
pub use skill_manifests::{SkillCommandRef, SkillManifest};

mod output;
mod renderer;

mod renderer_wire;

pub use output::{ExitClass, OutputContract, StdoutPurpose};
pub use renderer::{
    AccessibilityPolicy, ClosedStdinPolicy, InheritancePolicy, PlainPolicy, RenderWidth,
    RendererContract, RendererField, RendererFieldLocalization, RendererRecord, StreamContent,
    TogglePolicy, TtyPolicy,
};

/// Top-level agent-context document.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentContext {
    /// Agent-context schema version string.
    pub schema_version: String,
    /// Stable machine-readable document kind.
    pub kind: String,
    /// Package or command surface name.
    pub package: String,
    /// Commands exposed by this package.
    pub commands: Vec<AgentCommand>,
    /// Profile support declared by the application.
    #[serde(default)]
    pub profiles: ProfilesDeclaration,
    /// Feedback support declared by the application.
    #[serde(default)]
    pub feedback: SupportDeclaration,
    /// Agent-native policy mode advertised for this command surface.
    #[serde(default)]
    pub policy: AgentPolicy,
    /// Skill manifests linked to this command surface.
    ///
    /// Defaults to the empty list. The defaulting rule matches the legacy
    /// compatibility table in `docs/agent-native-cli-design.md` §8.1.
    /// Validation against the real command tree is deferred to roadmap
    /// item 6.3.2.
    #[serde(default)]
    pub skill_manifests: Vec<SkillManifest>,
}

impl AgentContext {
    /// Creates an empty context for a package using the current schema version.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use ortho_config::{AgentContext, ORTHO_AGENT_CONTEXT_SCHEMA_VERSION};
    ///
    /// let context = AgentContext::new("example-cli");
    /// assert_eq!(context.schema_version, ORTHO_AGENT_CONTEXT_SCHEMA_VERSION);
    /// assert_eq!(context.package, "example-cli");
    /// assert!(context.commands.is_empty());
    /// assert!(context.skill_manifests.is_empty());
    /// ```
    #[must_use]
    pub fn new(package: impl Into<String>) -> Self {
        let package_name = package.into();
        Self {
            schema_version: ORTHO_AGENT_CONTEXT_SCHEMA_VERSION.to_owned(),
            kind: agent_context_kind(&package_name),
            package: package_name,
            commands: Vec::new(),
            profiles: ProfilesDeclaration::unsupported(),
            feedback: SupportDeclaration::default(),
            policy: AgentPolicy::default(),
            skill_manifests: Vec::new(),
        }
    }
}

/// Metadata for one invocable command.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentCommand {
    /// Invocation path, for example `["cargo", "orthohelp"]`.
    pub path: Vec<String>,
    /// Concise command-selection summary when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Canonical verb when known, for example `get`, `list`, or `apply`.
    #[serde(default)]
    pub canonical_verb: Option<String>,
    /// Declared command inputs.
    #[serde(default)]
    pub inputs: Vec<AgentInput>,
    /// Machine or human output modes declared by the command.
    #[serde(default)]
    pub output_modes: Vec<String>,
    /// Whether the command can prompt or block for user interaction.
    #[serde(default)]
    pub interaction_mode: InteractionMode,
    /// Mutation boundary declared for the command.
    #[serde(default)]
    pub mutation_effect: MutationEffect,
    /// Confirmation or prompt bypass flag, for example `--force`.
    ///
    /// Serialized as explicit `null` when absent, matching the schema-v1
    /// optional-field convention.
    #[serde(default)]
    pub bypass_flag: Option<String>,
    /// Dry-run flag name, for example `--dry-run`.
    ///
    /// Serialized as explicit `null` when absent, matching the schema-v1
    /// optional-field convention.
    #[serde(default)]
    pub dry_run_flag: Option<String>,
    /// Asynchronous submission contract for commands that enqueue work.
    #[serde(default)]
    pub async_submission: Option<AsyncSubmission>,
    /// Delivery route contract for commands that send artefacts elsewhere.
    #[serde(default)]
    pub delivery_route: Option<DeliveryRoute>,
    /// Pagination contract when the command lists bounded resources.
    #[serde(default)]
    pub pagination: Option<PaginationContract>,
    /// Short examples suitable for agent prompt context.
    #[serde(default)]
    pub examples: Vec<AgentExample>,
    /// Declared human and machine rendering for this command.
    ///
    /// Defaults to the documented legacy compatibility values: human support
    /// `true`, machine support `false`. Those are not observed runtime
    /// capability, and undeclared policy stays absent rather than becoming an
    /// affirmative promise.
    #[serde(default)]
    pub renderer: RendererContract,
    /// Declared structured-output capability for this command.
    ///
    /// Absent (`None`) means the author declared nothing, which is distinct
    /// from a present block that explicitly declines JSON support. Omitted from
    /// the wire when absent, like [`AgentCommand::summary`] and the optional
    /// profile fields; this is an additive schema-v1 exception to the
    /// explicit-`null` convention. A present `null` is invalid rather than a
    /// second spelling of absence.
    #[serde(
        default,
        deserialize_with = "crate::agent_context::output::deserialize_contract",
        skip_serializing_if = "Option::is_none"
    )]
    pub output: Option<OutputContract>,
}

/// Asynchronous submission metadata for a command.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AsyncSubmission {
    /// Submission style, such as inline execution or queued work.
    pub mode: AsyncSubmissionMode,
    /// Optional noun used for submitted work, for example `job` or `run`.
    #[serde(default)]
    pub noun: Option<String>,
}

/// Supported asynchronous submission styles.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AsyncSubmissionMode {
    /// Command completes before returning to the caller.
    Inline,
    /// Command submits work and returns a handle.
    Submit,
}

/// Delivery metadata for generated or submitted artefacts.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeliveryRoute {
    /// Whether delivery is supported for this command.
    pub supported: bool,
    /// Optional delivery target name, such as `stdout`, `file`, or `remote`.
    #[serde(default)]
    pub target: Option<String>,
}

/// Metadata for one command input.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentInput {
    /// Stable input name without leading flag punctuation.
    pub name: String,
    /// Long CLI flag when the input is available as an option.
    #[serde(default)]
    pub long: Option<String>,
    /// Semantic value type, for example `string`, `bool`, or `path`.
    #[serde(default)]
    pub value_type: Option<String>,
    /// Whether callers must supply the input.
    #[serde(default)]
    pub required: bool,
    /// Declared default value when present and stable.
    #[serde(default)]
    pub default: Option<String>,
    /// Allowed values for enum-like inputs.
    #[serde(default)]
    pub enum_values: Vec<String>,
    /// One-based positional index when the input is an operand.
    ///
    /// Absent for named flags. An agent that supplies operands must order them
    /// by this index, which is the same one-based index clap assigns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub positional: Option<u16>,
    /// CLI value placeholder when the input takes a value.
    ///
    /// Populated from `CliMetadata.value_name`, so an agent can show the
    /// operand or option placeholder the documentation uses. Absent for
    /// switches and for inputs with no declared placeholder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_name: Option<String>,
    /// Short CLI flag when the input is available as an option.
    ///
    /// Carried separately from [`Self::long`] so a short-only option stays
    /// invocable for a consumer that never sees the documentation IR.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub short: Option<char>,
    /// Whether a positional operand must be introduced by `--`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub last: bool,
}

/// Reports whether a boolean is false, so an absent flag is omitted.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if requires a reference argument"
)]
const fn is_false(value: &bool) -> bool {
    !*value
}

/// Compact example command line and optional expected output mode.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentExample {
    /// Example command line.
    pub command: String,
    /// Output mode used by the example.
    #[serde(default)]
    pub output_mode: Option<String>,
}

/// Boolean support declaration used for optional agent-native capabilities.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupportDeclaration {
    /// Whether the capability is supported.
    pub supported: bool,
}

/// Agent-native policy mode advertised by a command surface.
///
/// The `exceptions` list records the invocation-shape exceptions the project
/// has committed to. It carries only the exception's identity (`kind`, `name`,
/// scope); the human-facing `reason` published in `policy-report.json` is
/// deliberately not copied into this agent-distributed artefact.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentPolicy {
    /// `off`, `warn`, or `deny`.
    pub agent_native: PolicyMode,
    /// Explicit project exceptions committed to by the command surface.
    #[serde(default)]
    pub exceptions: Vec<PolicyException>,
}

impl Default for AgentPolicy {
    fn default() -> Self {
        Self {
            agent_native: PolicyMode::Warn,
            exceptions: Vec::new(),
        }
    }
}

/// One policy exception advertised in agent context.
///
/// `kind` is string-typed on the wire for forward tolerance: a consumer that
/// does not recognize a future kind ignores it rather than failing. There is
/// no `reason` field here (see [`AgentPolicy`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PolicyException {
    /// Whether the exception names a verb or a flag.
    pub kind: String,
    /// Verb or flag name, written the way it appears on the command line.
    pub name: String,
    /// Optional command path the exception is scoped to.
    #[serde(default)]
    pub command_path: Option<String>,
}

/// Enforcement mode for agent-native policy.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PolicyMode {
    /// Do not run policy checks.
    Off,
    /// Emit findings without failing the command.
    Warn,
    /// Treat matching findings as hard failures.
    Deny,
}

/// Prompting or interaction behaviour for a command.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InteractionMode {
    /// Legacy or undeclared interaction behaviour.
    #[default]
    Unknown,
    /// Command does not prompt and can run unattended.
    NonInteractive,
    /// Command may require operator interaction.
    Interactive,
}

/// Mutation boundary for a command.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MutationEffect {
    /// Legacy or undeclared mutation behaviour.
    #[default]
    Unknown,
    /// Read-only command.
    ReadOnly,
    /// Command may write local or remote state.
    Write,
    /// Command may delete local or remote state.
    Delete,
    /// Command submits asynchronous work.
    Submit,
}

/// Pagination metadata for list-style commands.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PaginationContract {
    /// Flag or field that controls result limits.
    #[serde(default)]
    pub limit_input: Option<String>,
    /// Flag or field that carries the continuation cursor.
    #[serde(default)]
    pub cursor_input: Option<String>,
}

#[cfg(test)]
mod tests;
