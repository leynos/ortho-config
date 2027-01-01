# cargo-orthohelp policy and agent-context API guide

This guide shows library consumers how to construct the two agent-native JSON
contracts. The ownership boundary is defined by
[ADR-0003](adrs/adr-0003-define-schema-ownership-for-agent-native-contracts.md):
`cargo_orthohelp` owns policy reports, while `ortho_config` owns reusable agent
context.

The rustdoc, the JSON examples in
[agent-native-cli-design.md](agent-native-cli-design.md) §3.2 and §3.3, and the
committed wire snapshots remain the canonical field references. The
compatibility rules are in
[agent-native-cli-design.md](agent-native-cli-design.md) §8.2. This guide
deliberately demonstrates construction and serialization without duplicating
those field references.

The examples assume compatible `cargo-orthohelp`, `ortho_config`, and
`serde_json` dependencies.

## Policy reports

Use `cargo_orthohelp::policy` to describe the outcome of one policy evaluation.
`PolicyReport::empty(mode)` creates a report with the current
`ORTHO_POLICY_REPORT_SCHEMA_VERSION`, `cargo-orthohelp` as its tool, no
results, and a zeroed summary. `PolicyReport::with_results(mode, results)`
creates the same report and derives its summary from `results`.

<!-- tested-example: api-guide-policy-report-constructors -->
```rust
use cargo_orthohelp::policy::{PolicyMode, PolicyReport};

fn main() {
    let report = PolicyReport::empty(PolicyMode::Warn);
    assert!(report.results.is_empty());
    assert_eq!(report.summary.total, 0);
}
```

Keep `results` and `summary` synchronized. `with_results` calls
`PolicySummary::from_results`, but the public fields can drift when callers
mutate them independently. Construct a replacement report with `with_results`
after changing results rather than editing counters by hand.

Build each `PolicyResult` with
`PolicyResult::new(rule_id, code, severity, message)`. The struct is
`#[non_exhaustive]`, so a struct literal does not compile outside
`cargo_orthohelp`; the constructors are the supported surface and leave the
type free to gain fields without a breaking release. `new` leaves `location` and
`replacement` absent.

Attach a source location with `.with_location(SourceLocation { .. })`. For a
file without a precise range, use `SourceLocation { file, range: None }`;
otherwise, populate the nested `SourceLocation`, `SourceRange`, and
`SourcePosition` literals. Both `line` and `column` are one-based.

Attach the canonical spelling a rule recommends with
`.with_replacement("--json")`. The field is canonical *usage*: its first
whitespace-delimited token is the canonical spelling and any remainder
describes the value, so an external reader can use it without knowing which
rule group produced the finding. An absent replacement is omitted from the
wire, which keeps reports written before the field existed byte-identical.

`PolicySummary::from_results` increments `off`, `warn`, and `deny` for the
matching `PolicySeverity`. Its `total` is always the number of results, not the
sum of only warning and denial findings.

`ORTHO_POLICY_REPORT_SCHEMA_VERSION` serializes as the top-level `version`
field. `cargo_orthohelp::policy::PolicyMode` and
`ortho_config::agent_context::PolicyMode` are distinct Rust enums with the same
wire values. The policy report model remains in `cargo_orthohelp` until a later
ADR extracts it.

### Serialize a report

The following complete example builds a deny-level result with a source range,
derives the summary, and prints formatted JSON.

<!-- tested-example: api-guide-policy-report-json -->
```rust
use cargo_orthohelp::policy::{
    PolicyMode, PolicyReport, PolicyResult, PolicySeverity, SourceLocation, SourcePosition,
    SourceRange,
};

fn main() -> Result<(), serde_json::Error> {
    let results = vec![
        PolicyResult::new(
            "agent-context-command-summary",
            "missing_summary",
            PolicySeverity::Deny,
            "Declare a concise command summary.",
        )
        .with_location(SourceLocation {
            file: "src/cli.rs".to_owned(),
            range: Some(SourceRange {
                start: SourcePosition {
                    line: 42,
                    column: 5,
                },
                end: SourcePosition {
                    line: 42,
                    column: 18,
                },
            }),
        })
        .with_replacement("summary"),
    ];
    let report = PolicyReport::with_results(PolicyMode::Deny, results);

    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
```

### Structured-output rule

`cargo_orthohelp::policy::rules::output::check_output` is the reusable
structured-output check that sits beside
`cargo_orthohelp::policy::rules::behaviour::check_behaviour`. It reports one
`json_support_missing` finding for every command whose declared stdout purpose
is `data` and whose JSON support is false or undeclared. Off mode returns an
empty report, and the rule never infers anything from a verb, flag, renderer
default, or parent command.

The check is not wired into `--check-agent-native`: that CLI path evaluates
configuration only and has no command metadata to inspect, so callers with a
compiled agent context invoke the rule directly. The example runs both checkers
over one context and reads each report's deny count.

<!-- tested-example: api-guide-output-policy -->
```rust
use cargo_orthohelp::policy::rules::behaviour::check_behaviour;
use cargo_orthohelp::policy::rules::output::check_output;
use cargo_orthohelp::policy::{PolicyInputs, PolicyMode};
use ortho_config::AgentContext;

fn main() -> Result<(), serde_json::Error> {
    let context: AgentContext = serde_json::from_value(serde_json::json!({
        "schema_version": "1",
        "kind": "demo.agent_context",
        "package": "demo",
        "commands": [{
            "path": ["demo", "get"],
            "interaction_mode": "non_interactive",
            "mutation_effect": "read_only",
            "output": { "stdout": "data" }
        }]
    }))?;

    let inputs = PolicyInputs::default();
    let behaviour = check_behaviour(&context, PolicyMode::Deny, &inputs);
    let output = check_output(&context, PolicyMode::Deny, &inputs);

    assert_eq!(behaviour.summary.deny, 0);
    assert_eq!(output.summary.deny, 1);
    Ok(())
}
```

### Global option glossary rule

`cargo_orthohelp::policy::rules::global_options::check_global_options` holds a
compiled agent context to the human-facing global option glossary in
`cargo_orthohelp::policy::vocabulary::global_options`. It reports
`global_option_near_miss` for a declared legacy or improvised spelling, and
`global_option_value` for a concept with a closed value set declared as a plain
boolean. Each finding's `replacement` is the canonical usage, whose first token
is the canonical spelling.

The rule group reads only what the context declares. On the root command it
reports every near-miss spelling, except that a structured-output spelling
declared with enumerated values that exclude `json` is silent because the
declaration rules the concept out; a boolean declaration is not
counter-evidence, whatever values it records. On a nested command it reports
one only when the declaration itself is evidence for the concept, so a domain
command's own `--color` is not judged. A concept the context does not declare
is never a finding, and a `flag` exception in the context's policy suppresses
one.

<!-- tested-example: api-guide-global-options-policy -->
```rust
use cargo_orthohelp::policy::rules::global_options::check_global_options;
use cargo_orthohelp::policy::{PolicyInputs, PolicyMode};
use ortho_config::AgentContext;

fn main() -> Result<(), serde_json::Error> {
    let context: AgentContext = serde_json::from_value(serde_json::json!({
        "schema_version": "1",
        "kind": "demo.agent_context",
        "package": "demo",
        "commands": [{
            "path": ["demo"],
            "inputs": [{
                "name": "no_emoji",
                "long": "no-emoji",
                "value_type": "bool"
            }]
        }]
    }))?;

    let report = check_global_options(&context, PolicyMode::Deny, &PolicyInputs::default());
    assert_eq!(report.summary.deny, 1);
    assert_eq!(
        report.results.first().and_then(|finding| finding.replacement.as_deref()),
        Some("--emoji auto|always|never")
    );
    Ok(())
}
```

### Exit-code taxonomy rules

Two independent, opt-in rules live in
`cargo_orthohelp::policy::rules::exit_codes`. Neither is composed into
`--check-agent-native`; both read a command declaration and report stable codes
and guidance.

`check_exit_codes(context, mode)` checks static coverage. It reports one
`exit_code_invalid` finding (rule `agent-native.output.exit-codes`) for a
command occurrence whose class list, duplicate names, dangling code targets, or
mixed success/failure roles contradict the contract; otherwise it reports one
`exit_code_missing` finding per declared class with no code, in declaration
order. An absent or empty output block makes no claim and yields nothing, and a
class with no code is reported whatever its name.

<!-- tested-example: api-guide-exit-codes-policy -->
```rust
use cargo_orthohelp::policy::PolicyMode;
use cargo_orthohelp::policy::rules::exit_codes::check_exit_codes;
use ortho_config::AgentContext;

fn main() -> Result<(), serde_json::Error> {
    let context: AgentContext = serde_json::from_value(serde_json::json!({
        "schema_version": "1",
        "kind": "demo.agent_context",
        "package": "demo",
        "commands": [{
            "path": ["demo", "run"],
            "interaction_mode": "non_interactive",
            "mutation_effect": "read_only",
            "output": {
                "exit_classes": [
                    {"name": "success", "meaning": "the run finished"},
                    {"name": "usage", "meaning": "the invocation was invalid"}
                ],
                "exit_codes": {"0": {"class": "success"}}
            }
        }]
    }))?;

    let report = check_exit_codes(&context, PolicyMode::Deny);
    assert_eq!(report.summary.deny, 1);
    assert_eq!(
        report.results.first().map(|finding| finding.code.as_str()),
        Some("exit_code_missing")
    );
    Ok(())
}
```

`check_json_diagnostics(command, status, records, mode)` compares one failed
invocation's observed process status and framed JSON failure records with the
declaration. An observation that cannot be checked — no valid non-empty
taxonomy, no normal status in `1..=255`, or no records — yields one
`json_diagnostic_uncheckable` finding rather than a clean report. Otherwise
each malformed record yields `json_diagnostic_invalid` and each well-formed
disagreement yields `json_diagnostic_mismatch`, with its one-based index. The
rule never echoes record bytes, so a diagnostic carrying a secret cannot leak
it into the report.

<!-- tested-example: api-guide-exit-diagnostics-policy -->
```rust
use cargo_orthohelp::policy::PolicyMode;
use cargo_orthohelp::policy::rules::exit_codes::check_json_diagnostics;
use ortho_config::AgentCommand;

fn main() -> Result<(), serde_json::Error> {
    let command: AgentCommand = serde_json::from_value(serde_json::json!({
        "path": ["demo", "run"],
        "interaction_mode": "non_interactive",
        "mutation_effect": "read_only",
        "output": {
            "exit_classes": [
                {"name": "usage", "meaning": "the invocation was invalid"},
                {"name": "tool_failure", "meaning": "a dependency failed"}
            ],
            "exit_codes": {"2": {"class": "usage"}, "5": {"class": "tool_failure"}}
        }
    }))?;

    let good = br#"{"class":"tool_failure","code":5}"#;
    let bad = br#"{"class":"usage","code":5}"#;

    let clean = check_json_diagnostics(&command, Some(5), &[good], PolicyMode::Deny);
    assert!(clean.results.is_empty());

    let report = check_json_diagnostics(&command, Some(5), &[good, bad], PolicyMode::Deny);
    assert_eq!(report.summary.deny, 1);
    assert_eq!(
        report.results.first().map(|finding| finding.code.as_str()),
        Some("json_diagnostic_mismatch")
    );
    Ok(())
}
```


### Select per-rule severity levels

`PolicyConfigMetadata::resolve()` produces the `PolicyConfig` and
`PolicyInputs` pair; pass those inputs as the trailing argument to a rule group
to substitute or suppress a finding by its stable identifier. `RuleLevels`
construction is checked and rejects unknown identifiers. Here the redundant
exception rule is promoted to `deny` while the malformed-exception rule is left
at its default.

<!-- tested-example: api-guide-per-rule-levels -->
```rust
use cargo_orthohelp::policy::rules::output::check_output;
use cargo_orthohelp::policy::{PolicyInputs, PolicyMode, PolicySeverity, RuleLevels};
use ortho_config::AgentContext;

fn main() -> Result<(), serde_json::Error> {
    let context: AgentContext = serde_json::from_value(serde_json::json!({
        "schema_version": "1",
        "kind": "demo.agent_context",
        "package": "demo",
        "commands": [{
            "path": ["demo", "get"],
            "output": { "stdout": "data" }
        }]
    }))?;
    let levels = RuleLevels::try_new([(
        "agent-native.output.json-missing",
        PolicySeverity::Warn,
    )])
    .expect("inventory identifier is accepted");
    let report = check_output(
        &context,
        PolicyMode::Deny,
        &PolicyInputs::with_rule_levels(levels),
    );
    assert_eq!(report.summary.warn, 1);
    assert_eq!(report.summary.deny, 0);
    Ok(())
}
```


## Agent context

Use `ortho_config::agent_context` to describe an invocable command surface.
`AgentContext::new(package)` accepts the caller-supplied package name and
creates empty `commands` and `skill_manifests`, default `profiles`, `feedback`,
and `policy`, the current `ORTHO_AGENT_CONTEXT_SCHEMA_VERSION`, and a `kind`
from `agent_context_kind`. Do not hand-format the discriminator:
`AGENT_CONTEXT_KIND_SUFFIX` and `agent_context_kind` define it.

<!-- tested-example: api-guide-agent-context-constructor -->
```rust
use ortho_config::AgentContext;

fn main() {
    let context = AgentContext::new("acme");
    assert_eq!(context.package, "acme");
    assert!(context.commands.is_empty());
}
```

Callers supply `package`, the declared commands, and any non-default capability
metadata. `AgentCommand` has no constructor, so build it as a struct literal.
Either assign the complete command set with `context.commands = vec![...]`, or
append an entry with `context.commands.push(...)`. When absent, `summary` is
omitted from JSON; the other optional `AgentCommand` fields serialize as `null`.

`ORTHO_AGENT_CONTEXT_SCHEMA_VERSION` serializes as the top-level
`schema_version` field. This differs from the policy report's top-level
`version` field.

### Serialize a context

This example shows both command-population patterns and prints the complete
context. The first command has a summary, while the appended command shows the
intentional omission of `summary` and `null` optional fields.

<!-- tested-example: api-guide-agent-context-json -->
```rust
use ortho_config::{
    AgentCommand, AgentContext, InteractionMode, MutationEffect, RendererContract,
};

fn main() -> Result<(), serde_json::Error> {
    let mut context = AgentContext::new("acme");
    let describe_command = AgentCommand {
        path: vec!["acme".to_owned(), "context".to_owned()],
        summary: Some("Describe the command surface.".to_owned()),
        canonical_verb: Some("get".to_owned()),
        inputs: Vec::new(),
        output_modes: vec!["json".to_owned()],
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
    };

    context.commands = vec![describe_command];
    context.commands.push(AgentCommand {
        path: vec!["acme".to_owned(), "status".to_owned()],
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
    });

    println!("{}", serde_json::to_string_pretty(&context)?);
    Ok(())
}
```
