# Architectural decision record (ADR) 0041: Exit-code taxonomy metadata

Renumbered from 0040 on 2027-01-01, after
[ADR-0040: Record visible clap choices](adr-0040-record-visible-clap-choices.md)
claimed the number first in shared history.

## Status

Accepted.

Date: 2027-01-01.

## Context and problem statement

ADR-0023 gave an author a way to declare stable exit classes through
`exit_class(name = "…", meaning = "…")`, and left numeric codes deliberately
absent. Roadmap 7.2.3 stopped at the declaration; the mapping, the check that
every documented class has a code, and the check that a JSON failure record
agrees with the process outcome were deferred to roadmap 7.2.5.

An agent that sees status `5` cannot use it while the metadata says only that a
class called `external_tool_failure` exists. It also cannot detect that a
command wrote `{"class": "usage", "code": 2}` and then exited `5`: no static
declaration can establish what a process actually emitted, and no observation
can establish what an author declared. The two questions therefore need
different answers and different entry points.

The mapping has to answer several design questions at once: which numbers a
portable contract admits, whether one class may answer to several numbers,
whether a class may describe both success and failure, whether a partial
mapping is legal, how duplicate JSON keys are treated when a reader decodes a
map, and which existing policy surface the new checks belong to. Left
undecided, each would be settled accidentally by whichever implementation
arrived first.

## Decision drivers

- The no-inference rule (design §8.1, ADR-0023): no code may be derived from a
  verb, flag, prose, language, parent command, or a process's numeric status
  alone.
- Portability: a documented code must mean the same thing on every supported
  platform, including Windows where process statuses are wider than a byte.
- Detection: a static check must not accept a declaration that a diagnostic
  could contradict, and an observation check must not accept a document that
  cannot be checked.
- Independent schema ownership (ADR-0003): the strict documentation IR, the
  tolerant agent-context wire, and the `cargo-orthohelp` bridge keep their own
  types at their existing module boundaries.
- Adoption cost: existing declarations have no numeric mapping, so the new
  checks must be opt-in and must not widen the existing policy groups.
- Safety: findings about a running command must not echo raw diagnostics or
  untrusted field text into a report.

## Requirements

### Functional requirements

- An author can map a numeric code to a declared class with a repeatable
  `exit_code(code = 5, class = "…")` entry inside `output(...)`.
- The mapping reaches documentation IR, localized IR, and agent context.
- A policy rule reports every declared class that has no code, and reports a
  malformed mapping once per command.
- A separate public library call compares an actual process status and typed
  failure records with a command's declaration, and a JSON adapter translates
  framed records before the rule sees them.

### Technical requirements

- No new runtime dependency and no shared crate.
- The JSON map is decoded from the original input, so a duplicate key cannot
  be collapsed before it is rejected.
- Every existing output snapshot, literal, and property generator is updated in
  the same change.
- Neither kind of finding carries a command path: a hand-built `AgentCommand`
  can put a sensitive path in `path`, so static coverage findings identify a
  command occurrence by its one-based position in command-path order. Observed
  findings carry no paths, raw diagnostics, or field text at all; static
  coverage findings may name a declared class after it matches the protocol
  grammar `[a-z][a-z0-9_]*`. An undeclared code target is never named: it has
  not passed that gate and is reported generically.

## Options considered

### Option A: Numeric map keyed by byte, separate static and observed checks

Accept the declared relations above: codes are byte-valued, one class may own
several codes, zero is success, a class cannot span the two roles, and each
question has its own entry point. The map is part of the existing `output`
block, so no second record has to agree with `exit_classes`.

### Option B: Encode the number inside `ExitClass`

Rejected. `ExitClass` is an ordered list of declarations with a free-form
`meaning`; adding a code there would make one list answer "which class does 5
report?" only by scanning, would forbid aliases unless the entry were repeated
(which would duplicate a meaning), and would put a second copy of the list in
front of the agent.

### Option C: A separate top-level taxonomy block

Rejected. A sibling block would duplicate every command's class list and create
a cross-reference rule that the schema cannot express: a reader would have to
decide which block wins when the two disagree. Keeping the mapping beside the
classes gives the rule one owner.

### Option D: A universal taxonomy with reserved codes

Rejected. The design explicitly refuses to impose a vocabulary (design §6.2.2).
Reserved codes such as `2` for usage would have to guess about commands whose
argument parser exits differently, and a mandatory zero would claim a success
status for commands that exit unconventionally.

| Topic                          | A: keyed map | B: code in class | C: separate block | D: reserved codes |
| ------------------------------ | ------------ | ---------------- | ----------------- | ----------------- |
| One owner for classes          | Yes          | Yes              | No                | Partial           |
| Aliases without duplication    | Yes          | No               | Yes               | No                |
| Direct lookup by status        | Yes          | No               | Yes               | Yes               |
| No imposed vocabulary          | Yes          | Yes              | Yes               | No                |
| Fits inside the `output` block | Yes          | Yes              | No                | Yes               |

_Table 1: Comparison of exit-code mapping representations._

## Decision outcome

### Attribute surface

The `output(...)` group gains a repeatable entry:

```rust,no_run
#[ortho_config(
    output(
        exit_class(name = "success", meaning = "The command completed"),
        exit_class(name = "external_tool_failure", meaning = "An external tool failed"),
        exit_code(code = 0, class = "success"),
        exit_code(code = 5, class = "external_tool_failure")
    )
)]
```

- `code` is an unsuffixed decimal integer literal from `0` through `255`, with
  no sign, suffix, other base, digit separator, or leading zero. Any other
  spelling is a hard error with the literal's span.
- `class` must match the existing class-name grammar `[a-z][a-z0-9_]*`.
- Entries may forward-reference classes declared in a later `output(...)`
  group, so relationship checks run after every group is collected.
- A repeated number, even one mapping to the same class, is a hard error: the
  wire map is keyed by number, so two entries would be indistinguishable.
- A target that names no declared class is a hard error.
- A class mapped to both code `0` and a positive code is a hard error, because
  it would claim success and failure with one name.
- An incomplete mapping is legal at the derive. Requiring a code for every
  class is the policy rule's job, so an author can adopt a taxonomy
  incrementally.

### Wire representation

Both schema owners gain an ordered `exit_codes` map keyed by a byte code whose
value is a record with one member:

```json
{
  "exit_codes": {
    "0": { "class": "success" },
    "2": { "class": "usage" },
    "5": { "class": "external_tool_failure" }
  }
}
```

- The documentation IR (`ortho_config::docs::OutputMetadata::exit_codes`) and
  the agent-context contract
  (`ortho_config::agent_context::OutputContract::exit_codes`) each own an
  `ExitCode { class: String }` record beside their own `ExitClass`, preserving
  ADR-0003's separate ownership. The key type is a byte map so numeric order is
  deterministic on every platform.
- A missing or empty map decodes as empty and is omitted when serialized. A
  present `null` map is a decode error on both surfaces, matching the existing
  `exit_classes` rule.
- Keys must be the canonical decimal spelling of a code from `0` through
  `255`. A reader validates each key against its rendered canonical form, so
  `"02"`, `"+2"`, `" 2"`, and `"256"` are rejected while `"\u0032"` decodes to
  `"2"`.
- A record must be a JSON object with exactly one string `class` member.
  Missing, repeated, `null`, and ill-typed members are rejected; unrelated
  future members are ignored.
- Duplicate numbers are rejected, including two spellings that decode to the
  same text such as `"2"` and `"\u0032"`. The map is decoded by a custom Serde
  visitor over the original entries, because materializing a generic JSON value
  first would overwrite one of them. This is a project decision rather than a
  reading of RFC 8259 §4, which leaves duplicate handling open.
- The `cargo-orthohelp` bridge parses the bridge's JSON into the typed schema
  before it materializes a generic value, so a duplicate key in bridge output
  fails at that first decode boundary rather than in a cached document.

### Policy rules

Two separate opt-in library rules sit in
`cargo_orthohelp::policy::rules::exit_codes`:

- `agent-native.output.exit-codes`, exposed as
  `check_exit_codes(context, mode)`. It reports `exit_code_invalid` once per
  command occurrence with a malformed class list (including duplicates), a
  dangling target, or a class shared by success and failure; otherwise it
  reports `exit_code_missing` once per uncovered class name in declaration
  order. Every declared class needs a code, including a documented success:
  exempting a name such as `success` would guess intent, and an error-only
  exemption would need a role the declaration does not carry. Messages identify
  the command by its one-based position in command-path order and never echo
  the path, and they name a class only when it is declared and grammar-valid,
  so a hand-built context cannot leak a sensitive path or an undeclared target.
- `agent-native.output.json-diagnostics`, exposed as
  `check_json_diagnostics(command, status, records, mode)`. A caller supplies
  the command, the real process status, and the complete set of failure records
  from one failed invocation, already translated into `DiagnosticRecord` values
  (`Parsed(FailureRecord { class, code })` or `Malformed`). The JSON wire
  contract for one framed record is a separate adapter,
  `cargo_orthohelp::diagnostic_records::parse_record`: records use top-level
  `class` and numeric `code` members, additional localized fields are accepted
  and ignored, the whole record must be valid UTF-8 including ignored fields,
  and the adapter classifies any malformed record without exposing parser error
  text. The policy rule itself parses no JSON. In an enabled mode it first
  reports one `json_diagnostic_uncheckable` when the taxonomy is absent or
  invalid, when the status is absent or outside `1..=255`, or when no record
  was supplied; otherwise it reports one finding per bad record in input order,
  with a one-based index: `json_diagnostic_invalid` for a record the adapter
  marked `Malformed`, and `json_diagnostic_mismatch` for a parsed pair that
  disagrees with the declaration or an unmapped status. The status is preserved
  as an optional signed integer so a signal termination stays distinguishable
  from an ordinary exit and is range-checked before it is narrowed.
  `PolicyMode::Off` returns an empty report without inspecting any record.
  Messages name the index and the expected relation only, never raw
  diagnostics, field text, secrets, or paths.

Neither rule is composed into `--check-agent-native`, which evaluates
configuration only and builds no bridge. Composing the rules belongs to the full
`check` surface of roadmap 7.2.9.

### Versions

The documentation IR keeps the producer version this branch inherited and does
not reserve a new one here; version policy stays with
[cargo-orthohelp design §12](../cargo-orthohelp-design.md) and ADR-0003. The
agent-context schema and the policy report remain version `1`: every addition
is optional, omitted when undeclared, and rejected rather than defaulted when
malformed.

## Goals and non-goals

- Goals:
  - Associate numeric process statuses with declared exit classes per command.
  - Report incomplete and malformed mappings statically.
  - Compare observed statuses with declarations through a public library call.
- Non-goals:
  - A universal class vocabulary, mandatory zero, or reserved codes.
  - Automatic process execution, stderr capture in production, or framing
    validation; roadmap 7.2.4 owns stream framing.
  - Rewriting application errors, or claiming that a declaration is true.
  - Inferring any mapping from a status alone, a name, a verb, or a locale.

## Migration plan

JSON stays compatible; the Rust source API does not.

- Every `OutputMetadata` and `OutputContract` literal gains
  `exit_codes: Default::default()` or an explicit map. Existing JSON without
  the member decodes unchanged.
- Older readers that do not know the member may ignore and lose additions when
  they re-encode a document.
- A manual map built by hand cannot reproduce what an overwritten duplicate
  hid from the reader; the reader's rejection is the only guarantee.
- Regenerate cached artefacts after the change rather than trusting a cache
  built by the previous tool version.

## Known risks and limitations

- A declaration can be untrue. The static rule checks consistency of a
  declaration; the observed rule checks only the records a caller supplies and
  cannot notice a record the caller withheld or a status it never saw.
- Zero applicable commands establish no compliance, so a passing report can
  mean "nothing was declared" rather than "everything is covered".
- A valid static map may mask absent evidence: no rule may synthesize an
  observation from metadata.
- Existing agent contexts gain new findings under the new opt-in rule; no
  existing rule's results change.

## Outstanding decisions

- Composing these rules into the full `check` command remains roadmap 7.2.9
  work; if that surface lands first, its integration contract is reviewed with
  the owner before full-check coverage changes.
- A command whose diagnostics use a different envelope must conform to the
  top-level `class`/`code` record or decline the contract by not calling the
  observed check.

## Architectural rationale

The map stays inside the existing `output` block, so the class list and its
numbers have one owner and no cross-reference rule is needed. Separate schema
owners keep ADR-0003 intact, and shared decoding rules live in one helper that
each owner wires into its own field. Splitting the static coverage rule from
the observed diagnostic check keeps "the declaration is complete" and "this
invocation's evidence matches it" distinguishable in both the API and the
report, which is what an agent consuming either result needs.

## References

- [Agent-native CLI assistance design §6.2, §6.2.2, §8.1, §8.2](../agent-native-cli-design.md).
- [ADR-0003: Define schema ownership for agent-native contracts](adr-0003-define-schema-ownership-for-agent-native-contracts.md).
- [ADR-0023: Explicit structured-output declarations](adr-0023-explicit-structured-output-declarations.md).
- [Cargo-orthohelp design §2.1, §3.2, §12](../cargo-orthohelp-design.md).
- [Execplan: Add exit-code taxonomy metadata](../execplans/7-2-5-exit-code-taxonomy-metadata.md).
