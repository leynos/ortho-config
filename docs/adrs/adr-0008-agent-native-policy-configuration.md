# Architectural decision record (ADR) 0008: Opt-in agent-native policy configuration

Status: Accepted.

Amended by ADR-0040 (2026-12-31).

Date: 2026-08-12.

## Context and problem statement

`cargo-orthohelp` generates documentation and agent-facing metadata for
configurations built with OrthoConfig. Roadmap item 7.1.1 introduces the first
enforcement surface for the agent-native command-line interface (CLI) design:
projects need a way to declare which command verbs and flags they are held to,
so agents and continuous integration (CI) can rely on a stable, canonical
vocabulary.

Two defaults collide unless separated. The shipped
`ortho_config::agent_context::AgentPolicy::default()` is `warn`, and the three
published golden agent-context snapshots advertise `"agent_native": "warn"`. A
new policy *check* is opt-in by design, so its enforcement default is `off`.
Reusing one default for both surfaces would either fail every unconfigured
project or silently advertise a mode the project never chose.

The question is where the policy lives, how it is enforced, how findings are
reported, and what the two defaults mean for each surface.

## Decision drivers

- Keep the feature opt-in: a package with no policy table checks nothing.
- Follow ADR-0003 schema ownership: the policy-report schema stays in
  `cargo_orthohelp::policy`; reusable agent-context types stay in
  `ortho_config::agent_context`.
- Keep machine-readable policy output separate from human diagnostics.
- Preserve published schema values (`ORTHO_POLICY_REPORT_SCHEMA_VERSION` and
  `ORTHO_AGENT_CONTEXT_SCHEMA_VERSION` stay `"1"`; additions are additive and
  serde-defaulted).
- Leave roadmap 7.1.2 a clean seam for per-rule lint rules.
- Avoid building the bridge crate for a policy check, so packages still
  adopting the toolchain can be checked.

## Options considered

### Option A: A dedicated policy file

A standalone `ortho-policy.toml` beside `Cargo.toml`.

Dedicated files only become necessary once configuration outgrows a metadata
table (prior art: cargo-dist). The 7.1.1 configuration — one mode plus an
exception list — is small, and `package.metadata.ortho_config` is already
parsed by the tool. Rejected.

### Option B: Reuse the advertised `warn` default for enforcement

Making `warn` the enforcement default would fail every project that has not
opted in. Rejected in favour of opt-in `off` enforcement (D9).

### Option C: Advertise the configured or overridden mode everywhere

Propagating the transient `--policy-mode` override into agent context would
misrepresent a one-off CI override as a project commitment. Rejected (D9).

### Option D: Free-form exception strings

Opaque strings lose the verb-versus-flag distinction, the mandatory reason, and
the optional command scope. Rejected in favour of structured exception tables
(D3).

## Decision outcome

### Configuration surface (D1)

The opt-in configuration surface is `[package.metadata.ortho_config.policy]` in
the target package's `Cargo.toml`:

```toml
[package.metadata.ortho_config.policy]
mode = "warn" # "off" (default), "warn", or "deny"

[[package.metadata.ortho_config.policy.exceptions]]
kind = "verb" # or "flag"
name = "get"
reason = "redundant but part of the migration surface"
command_path = "fixture" # optional; space-separated command path scope
```

Unknown keys inside the policy table are rejected (strict
`deny_unknown_fields`, D7), so a misspelt option fails in all modes instead of
silently disabling policy. The `rules` key is reserved for roadmap 7.1.2 and is
therefore also rejected until then; this is a documented version-skew
consequence (older pinned tools hard-fail on newer policy keys).

Exceptions are structured allowlists (D3): `kind` distinguishes verbs from
flags, `reason` is mandatory so exceptions stay honest and reviewable, and
`command_path` optionally scopes an exception to one command.

### Command surface (D11)

`cargo orthohelp --check-agent-native [--policy-mode <off|warn|deny>]` resolves
the package and parses the metadata table only, then evaluates and writes the
report — without building the bridge crate or requiring `root_type`, a library
target, or an `ortho_config` dependency. When a generator `--format` is
explicitly requested in the same invocation, the check runs first and the
generator pipeline follows; the default `--format ir` is treated as "not
explicitly requested" when `--check-agent-native` is present (clap
`ValueSource` detection). `--policy-mode` declares
`requires = "check_agent_native"` and overrides the configured mode for the
report only.

### Report channel and exit behaviour (D5, D6)

`--check-agent-native` always writes `policy-report.json` atomically to the
output directory and emits the same compact JSON document to standard output,
followed by a newline. It then prints a one-line human summary to standard
error. In `deny` mode with deny-level findings, the command returns a
`PolicyViolation` error after the report has been written and emitted, so both
machine-readable channels remain available when CI gates on the exit code. The
exit code (1) is shared with generic tool failure; the report's `summary.deny`
is documented as the authoritative CI signal. When an explicit generator format
is also requested, the policy report owns stdout to keep the stream to one JSON
document.

### Two defaults (D9)

Enforcement default and advertisement default are distinct. The enforcement
default is `off`: a package with no policy table checks nothing and the feature
is opt-in. The agent context continues to advertise `AgentPolicy::default()`
(`warn`) when no policy table is present, preserving the shipped version-1 wire
values and the early-adoption-defaults-to-warnings intent. Only a configured
policy table changes the advertised mode to the configured value. The transient
`--policy-mode` override affects only the policy report's effective mode, never
the generated agent context, which records what the project has committed to
rather than what one invocation used.

### Exception visibility (D12)

The full exception shape including `reason` is published in
`policy-report.json`. The agent-context mirror type
(`ortho_config::agent_context::PolicyException`) carries only string-typed
`kind`, `name`, and optional `command_path` — never `reason` — so internal
context written for maintainers is not distributed to third-party agents.
Single-point `From` conversions in `cargo-orthohelp` map between the policy and
agent-context mirrors so they cannot drift.

### Evaluator seam and vocabulary (D14)

The evaluator is
`evaluate(config: &PolicyConfig, inputs: &PolicyInputs) -> PolicyReport`, where
`PolicyInputs` is `#[non_exhaustive]` and empty in 7.1.1. The report gains
additive, serde-defaulted `exceptions` and `vocabulary` fields (the latter
populated from the canonical `vocabulary` constants, D2), plus
`PolicyReport::with_details`. The 2026-11-30 amendment records that rule groups
take a compiled `AgentContext` instead, and that `PolicyResult` gained an
additive `replacement: Option<String>` without a schema bump.

### Off-mode loudness (D13)

When the effective mode is `off`, the stderr summary is deliberately loud, for
example:
`policy mode off (no [package.metadata.ortho_config.policy] table
found); nothing was checked; report: …`.
Strict unknown-key handling applies *inside* the policy table only; a misspelt
table name still resolves to `off` (the residual typo gap), so the users' guide
documents a CI recipe asserting the mode
(`jq -e '.mode != "off"' policy-report.json`) to reject off mode.

## Goals and non-goals

- Goals:
  - Deliver the configuration and reporting machinery only; off-policy
    vocabulary diagnostics are roadmap 7.1.2.
  - Expose configured exceptions and canonical vocabulary in policy output.
  - Make the check usable for packages without a buildable bridge.
- Non-goals:
  - Implement vocabulary lint rules (`info`, `ls`, `--format=json`, and so
    on); those are 7.1.2.
  - Change the shipped agent-context default value or rewrite published
    snapshots beyond the additive empty `exceptions` field.
  - Bump either schema version constant.

## Known risks and limitations

- A misspelt table *name* resolves to `off`, producing a never-gating gate.
  Mitigated by the loud off-mode summary and the CI mode-assertion recipe.
- The deny exit shares code 1 with generic tool failure. Mitigated by the
  report artefact as the authoritative signal (D6).
- The agent-context `exceptions` field changes existing golden snapshots by
  one additive field; that diff was reviewed deliberately in Milestone 4.

## Consequences

- Projects opting in declare a mode and optional exceptions in
  `[package.metadata.ortho_config.policy]`.
- `policy-report.json` is machine-stable and versioned, carrying `mode`,
  `results`, `summary`, `exceptions`, and `vocabulary`.
- Agent context advertises the configured mode and exceptions (without
  reasons) once a policy table exists, and keeps the shipped `warn` default
  otherwise.
- Roadmap 7.1.2 can plug per-rule levels into the reserved `rules` key and
  bridge IR into `PolicyInputs` additively.

## References

- [Agent-native CLI assistance design](../agent-native-cli-design.md) §3.3 and
  §5.
- [OrthoConfig IR documentation design for
  cargo-orthohelp](../cargo-orthohelp-design.md) §6.3.2.
- [Execution plan for roadmap 7.1.1](../execplans/7-1-1-opt-in-agent-native-policy-configuration.md).
- [ADR-0003: Define schema ownership for agent-native contracts](adr-0003-define-schema-ownership-for-agent-native-contracts.md).

## Amendment (2026-11-14): explicit check and gen operations

The requested command-surface direction is `cargo orthohelp check` for policy
checking and `cargo orthohelp gen` for documentation and agent-context
generation. [Roadmap item 7.2.9](../roadmap.md) owns implementation; the
[design amendment](../cargo-orthohelp-check-gen-design.md) specifies the
contract for review. This record does not claim that those commands already
exist.

D11's no-bridge guarantee continues to govern the deprecated
`--check-agent-native` form and its canonical replacement,
`check --scope config`. It does not prohibit the new full `check` operation
from obtaining command metadata and calling the reusable behaviour and output
checkers. Bare generation remains a deprecated alias for `gen`. Preserve the
legacy combined check/generation path, warning only on stderr and retaining its
single-report stdout contract.

D9's enforcement defaults and override boundary remain unchanged, as do D5/D6's
report channels and existing process statuses. The new operation adds explicit
execution coverage so disabled or excluded checks cannot be mistaken for a
clean evaluation. Missing metadata during an enabled full check is a failure,
not permission to fall back silently to configuration-only checking.

7.2.3 continues independently as the metadata and reusable-output-checker
producer. 7.2.9 owns CLI integration and meets that producer at its public API
and real-process acceptance test. This amendment neither expands 7.2.3 nor
blocks its implementation; full 7.2.9 completion requires that integration.

## Amendment (2026-11-30): one diagnostic type and one replacement definition

Roadmap items 7.1.2 and 7.1.3 both emit findings from reusable rule groups over
a compiled agent context. They share two things and nothing else, so that a
project configuring one exception sees one behaviour and a consumer parsing one
report reads one shape.

**One diagnostic type.** `PolicyResult` is the only finding type. It gains a
`replacement` field and becomes `#[non_exhaustive]`; construction outside the
crate uses `PolicyResult::new` with `with_replacement` and `with_location`.
This is a source break of a type released in v0.11.0 and is recorded in the
v0.13.0 migration guide. `replacement` is omitted from the wire when absent, so
the report schema stays version `1` and existing reports serialize unchanged.

**One definition of `replacement`.** For every rule group it holds the
canonical *usage*: its first whitespace-delimited token is the canonical option
or verb, and any remainder describes the value, as in `--json` or
`--emoji auto|always|never`. This supersedes D14's narrower reading of a
replacement as a bare canonical spelling. A consumer may therefore read the
first token without parsing the rest, and a listener need not consult the
report's `vocabulary` block to learn the recommended usage; D14's vocabulary
block remains as it was.

**One exception matcher.** `ExceptionScope` is the only implementation of "does
this exception cover this finding". Every rule group and the skill-manifest
validator converts its exception to that type and calls `covers`; no consumer
restates how a kind, a name, or a command-scoped exception matches. An
unrecognized wire exception kind covers nothing.

D11's no-bridge guarantee for `--check-agent-native` is unchanged: these rule
groups are library APIs over a compiled agent context, and roadmap 7.2.9 owns
composing them into `cargo orthohelp check`.

## Amendment (2026-11-30): vocabulary rules over agent context

D14 expected the rule groups to receive bridge metadata through `PolicyInputs`.
The delivered design instead gives each group its own entry point over a
compiled `AgentContext`:

- `check_behaviour(context, mode)` (7.2.1, delivered);
- `check_output(context, mode)` (7.2.3, delivered);
- `check_vocabulary(context, mode)` (7.1.2, delivered); and
- `check_global_options(context, mode)` (7.1.3, delivered).

This section supersedes the forward-looking statements the record makes about
7.1.2 above: the "clean seam" in the decision summary, the `rules`-key
reservation, the sentence that 7.1.2 passes the bridge IR through
`PolicyInputs`, the goal that vocabulary diagnostics are 7.1.2, the matching
non-goal, and the consequence about `PolicyInputs`. Those statements are left
as written because an accepted record is not rewritten in place.

`PolicyInputs` stays empty and `#[non_exhaustive]`, reserved for
configuration-scoped inputs such as per-rule levels. Two reasons decide this.
First, the configuration-only check keeps D11's no-bridge guarantee: a rule
that needs command metadata takes the metadata as an argument rather than
forcing `evaluate` to acquire it. Second, the planned 7.2.9 will compose one
report from per-group evaluators and record per-group coverage, so the composed
report can say which rules it evaluated; a single evaluator fed through one
input struct could not distinguish a group that ran from one that did not. No
current CLI path calls these groups; they are library entry points awaiting
that composition.

The shared foundation is delivered with 7.1.2:

- `cargo_orthohelp::policy::ExceptionScope`, in
  `policy/config/scope/mod.rs`, is the only implementation of "does this
  exception cover this finding". The skill validator delegates to it and no
  rule restates it. A wire exception whose `kind` the crate does not recognize
  covers nothing, so forward tolerance cannot widen what an exception silences.
- `PolicyResult` is `#[non_exhaustive]` and built with `new`,
  `with_replacement`, and `with_location`. Its additive
  `replacement: Option<String>` is canonical *usage*: the first
  whitespace-delimited token is the canonical spelling and any remainder
  describes the value. The field is defaulted and skipped when absent, so
  reports and golden snapshots written before it existed remain byte-identical
  and both schema versions stay `"1"`.

D1's reserved `rules` key is not implemented here. A per-rule severity lattice
has no consumer yet and would change every group's signature at once, so the
reservation now points at a roadmap stub rather than at 7.1.2.

The delivered rules are `agent-native.vocabulary.noncanonical-verb` and
`agent-native.vocabulary.noncanonical-flag`. They read only declared metadata:
values reach agent context only through
`#[ortho_config(value(type = "enum(…)"))]`, so an unannotated clap `ValueEnum`
produces no finding. Two table corrections accompany them and change the skill
validator's unreleased advice: `--skip-confirmations` now maps to `--force`,
`json` values compare ignoring ASCII case, and there is no `--plain` advice for
`--format text`.

## Amendments

On 2026-12-31, [ADR-0040](adr-0040-record-visible-clap-choices.md) superseded
the limitation that only an explicit OrthoConfig enum override supplies
choices. IR 2.2 also records visible canonical values from eligible clap
parsers. The vocabulary rules continue to require declared evidence.

## Amendment (2027-01-01): per-rule severity levels

Roadmap item 7.1.5 implements the reserved `rules` table inside
`[package.metadata.ortho_config.policy]` and carries validated levels through
the `PolicyInputs` seam. This amendment supersedes the forward-looking
statements that `rules` remains rejected and that `PolicyInputs` stays empty;
those earlier statements remain as history above.

**Configuration shape (D15).** `policy.rules` is a partial map from the exact
stable rule identifier to one of the exact lowercase wire levels `off`, `warn`
or `deny`. The complete accepted inventory is:

| Group            | Stable rule identifiers                                                                         |
| ---------------- | ----------------------------------------------------------------------------------------------- |
| `config`         | `agent-native.config.malformed-exception`, `-redundant-exception`, `-duplicate-exception`       |
| `behaviour`      | `agent-native.behaviour.destructive-bypass`, `-prompt-bypass`, `-bypass-unknown`, `-undeclared` |
| `output`         | `agent-native.output.json-missing`                                                              |
| `vocabulary`     | `agent-native.vocabulary.noncanonical-verb`, `-noncanonical-flag`                               |
| `global-options` | `agent-native.global-options.near-miss`, `-value`                                               |

Absent and empty tables mean "no configured levels". The whole table is
validated strictly during metadata deserialization, before mode selection and
even for rule groups an invocation does not evaluate. Unknown identifiers,
codes in place of identifiers, wrong case or whitespace, quoted or unquoted
dotted-key nesting, nulls, numbers, arrays, nested objects and unknown level
strings are rejected; sibling keys remain strict. TOML dotted keys must be
quoted because the unquoted form creates nested tables. Duplicate keys fail in
TOML itself, and a materialized JSON object cannot recover them, so the last
entry wins there. Diagnostics name the failing category only and never echo the
raw identifier or level.

**Off, substitution and suppression (D16).** `off` mode yields no findings
regardless of configured levels. In an enabling mode, each evaluator builds its
ordered eligible findings after its existing predicates and exceptions, then
passes the rows through one shared private helper. A configured `off` level
omits matching rows; a configured `warn` or `deny` level substitutes the exact
identifier's severity; an absent level keeps the evaluator's default. All other
fields, row order, repeated occurrences, vocabulary and exception details
survive unchanged. Configuration rules keep intrinsic defaults — malformed
deny, redundant and duplicate warn — while command rule groups default to the
effective mode. A configured level may suppress a semantic malformed-exception
finding but never a metadata parse failure. Per-rule levels add no exception
support to any rule group.

**Representation and ownership (D17).** `RuleLevels` is an opaque validated map
with checked construction, lookup, length and iteration; it is reachable on
`PolicyConfigMetadata.rules` and inside `PolicyInputs`. `PolicyInputs` remains
`#[non_exhaustive]` with private storage and gains `with_rule_levels` and
`rule_levels()`. `PolicyConfigMetadata` exposes consuming
`resolve() -> (PolicyConfig, PolicyInputs)` and a borrowed `advertisement()`
projection for agent context, replacing lossy `From` conversions. The private
`apply_rule_levels` helper in the serde-free `policy/levels.rs` domain module
is the only placement of level policy and is called once by each evaluator
before report construction; `policy/config/rule_levels.rs` keeps only the
strict serde adapter and bounded wire diagnostics; renderers and the skill
validator never read it.

**Status, reporting and isolation (D18).** Summary counts derive from the
surviving rows, with total equal to warn plus deny. The report mode stays
global. Given successful I/O, the policy process fails exactly when the
effective mode is `deny` and a deny row survives; explicit deny under a `warn`
effective mode changes counts and exits 0, and denial exits 1 only after the
report has been written and emitted. Usage errors remain status 2 and
operational failures keep their existing categories. Generation advertises the
same configured mode, exceptions and vocabulary as before: levels, report-mode
overrides and exception reasons never enter agent context. Source breaks are
limited to the reserved `rules` key now being accepted, the replacement of the
two lossy `From` paths, the trailing `&PolicyInputs` argument on the four rule
groups, and the new `RuleLevelError` type; the report schema remains version 1.
