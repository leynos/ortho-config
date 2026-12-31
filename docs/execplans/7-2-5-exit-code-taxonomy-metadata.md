# 7.2.5 Add exit-code taxonomy metadata

Status: APPROVED by the user on 2027-01-01, including A1–A4, with
implementation proceeding.

Branch: `7-2-5-exit-code-taxonomy-metadata`

Implementation base: `11e9069e18413e43995bf0cf2272c2d67928867c` (approved
planning tip; stacks on `7-2-4-json-mode-stream-contract` at `f9ad64a0e`, which
stacks on `7-1-4-record-clap-possible-values-in-ir` at `9fe2fd767`).

This execution plan (ExecPlan) is a living document. Update the progress,
decisions, risks, evidence, trace links and outcomes at every checkpoint.

## Purpose / big picture

An agent should be able to look up status 5 for one command, discover
`external_tool_failure`, and detect a diagnostic that instead blames usage.
Today an author can explain a class but cannot associate it with a number.
Provide that association, a lint for incomplete declarations and a separate
lint for actual JSON failure records. A static check cannot establish what an
application wrote. Keep the two results distinguishable.

Planning changes only this file. Leave [roadmap 7.2.5](../roadmap.md) open. No
implementation, new architectural decision record (ADR), dependency, proof,
snapshot refresh, merge or release is authorized by this draft.

## Conformance basis

The baseline is `origin/7-2-4-json-mode-stream-contract` at
`f9ad64a0ec0f96e19476973e190f42a522317f2f`. All repository references below use
that revision. No separate terms of reference govern this task.

- R1 links the first 7.2.5 checkbox and
  [agent-native design §6.2.2](../agent-native-cli-design.md) to EP-M1.
  Demonstrate the same command-local mapping in both generated formats.
- R2 links the second checkbox and §6.2.2 to EP-M2. Report exactly the
  uncovered classes and invalid relationships, including legacy declarations.
- R3 links the third checkbox and §§6.2–6.2.2 to EP-M3. Compare observed
  diagnostic pairs with the selected command and process outcome.
- R4 applies across all three. Preserve independent schema ownership under
  [ADR-0003](../adrs/adr-0003-define-schema-ownership-for-agent-native-contracts.md),
  explicit declarations under
  [ADR-0023](../adrs/adr-0023-explicit-structured-output-declarations.md),
  agent-native §§8.1–8.2, and
  [cargo-orthohelp design §12](../cargo-orthohelp-design.md). Follow
  [check/gen §§4–6](../cargo-orthohelp-check-gen-design.md) for separation of
  configuration and compiled metadata checks.

## Context and orientation

Start at [contents](../contents.md) and
[repository layout](../repository-layout.md). Roadmap 7.2.3 is checked. Its
`exit_class(name = "…", meaning = "…")` is an ordered, unique declaration with
a non-blank meaning. Its `check_output` reports `json_support_missing` for data
commands. Retain both. The explicit numeric and consistency deferrals in §6.2.2
are precisely R1–R3.

At this base [7.2.4](7-2-4-json-mode-stream-contract.md) is approved, still
unchecked and unimplemented. It is the stacking base, not a second roadmap
dependency. Its D5 assigns diagnostic fields here and framing there. Its D20
concerns `check_json_mode` only. Neither that function nor 7.2.9's full
`check`/`gen` surface is a prerequisite. The existing `--check-agent-native` is
configuration-only. Roadmap 8.1.1 owns the tool's own JSON mode. Its current
stderr can contain human and child output. Do not claim it conforms.

[7.1.4](7-1-4-record-clap-possible-values-in-ir.md) records work through EP-M2.
Its tests already expect intermediate representation (IR) 2.2. The 2.0 example
in §8.2 and 2.1 text in §12 cannot select the producer version here. The
approved D11 and D19 reading L gives changed output for unchanged inputs its
own minor and lets omitted optional additions inherit the current minor. Before
EP-M1 reconcile the actual producer, tests and §12 with the parent. If the
parent's documentation is still pending, obtain owner resolution of the wording
before proceeding. Never redo the parent's version bump, combined fixture,
cache redesign or roadmap closure.

CodeGraph located the derive parser in
`ortho_config_macros/src/derive/parse/output_attrs.rs`, parsed types in
`doc_types.rs` beside it and emission in `derive/generate/docs/output.rs`. In
`ortho_config/src/`, `docs/ir/output.rs` owns `OutputMetadata` and
`agent_context/output.rs` owns `OutputContract`. Both have their own
`ExitClass`. The bridge builds a selected package to obtain documentation JSON.
In `cargo-orthohelp/src/`, `schema/mod.rs` re-exports the IR,
`bridge_ir_to_agent_context` projects protected fields out and
`agent_context/output.rs::map_output` converts each command. Follow
`policy/rules/output.rs` for report construction, stable path ordering and
severity. The older output tests, property generators, schema snapshots,
compile fixtures, nested command fixture and guide examples all construct or
consume these records.

The 7.2.4 budget survey records that 7.2.1 estimated 30 files and 1,500 Rust
lines but delivered 89 and 2,838 because tests were undercounted. No size
history was recorded for 7.2.2. The closer 7.2.3 changed 96 non-plan files,
about 1,006 production and 3,236 test Rust lines plus 233 fixture and snapshot
lines, 15 configuration and 763 documentation lines, without a numeric ceiling.
No successive approved increases were identified. The 7.2.4 estimates are
prospective.

## Constraints

Keep configuration precedence (defaults, file, environment, command line), clap
dispatch, help, localized diagnostics, locale selection, redaction, stream
ownership, output paths and cache policy unchanged. No inference from verbs,
flags, prose, language, parent commands or a process's numeric status alone.
Keep the tool's own 0 success, 1 failure, 2 usage and policy `summary.deny`
separate from target metadata and from string finding codes.

Exclude a universal class vocabulary, automatic process execution, stderr
capture in production, framing validation, application error rewriting,
success-stream informational messages, new CLI switches, and changes to 7.2.6
or later roadmap tasks. No new runtime dependency or shared crate. Keep files
within 400 lines. Respect the shared Cargo cache and compiler admission. Use
CodeGraph MCP exclusively for exploration, reporting any gap.

## Owner decisions before implementation

Only the owner can approve this plan and these proposed public contracts. The
exact action is “Approve 7.2.5 including A1–A4 and proceed”. Record that
decision and date here before implementation. A partial decision leaves the
draft pending. No owner-only installation or execution is anticipated.

- A1. Use command-specific unsigned byte codes, with zero denoting success
  when supplied. Several nonzero codes may identify the same class. A class
  cannot span success and failure. No reserved names or mandatory zero. Wider
  platform statuses would require a different portable contract.
- A2. Require a code for **every** declared class under the new opt-in lint.
  This deliberately includes documented successes. Legacy declarations have no
  error discriminator. Exempting a name such as `success` guesses intent. An
  error-only exemption would need an explicit role and a legacy decision.
- A3. Check actual failure observations through a public library call. Use
  top-level `class` and numeric `code` on every failure record, including JSON
  Lines. Applications with another envelope must supply conforming records or
  decline this contract. Static samples cannot certify execution.
- A4. Adopt reading L for R1, retain context and report version 1, accept
  the Rust source migration below and publish separate opt-in library rules. No
  implicit extension of the existing policy groups. If 7.2.9 has landed by
  implementation, review its integration contract with the owner before
  changing full-check coverage. Never count absent observations as checked.

## Verification plan

### Abstract model

For each command occurrence let D be the set of declared names, retaining the
original list for order and meanings. Let R be a sequence of numeric code and
name pairs before insertion. Each code occurs at most once. The induced partial
function M maps codes to names. Its range must be a subset of D. The image of
zero, if present, must be disjoint from the images of positive codes. Coverage
requires D minus range(M) to be empty. An empty D and empty R give zero
applicable declarations.

An observation consists of a selected command, an optional mathematical process
status s and a finite ordered slice of already framed raw JSON records from one
failed invocation. A checked match requires a nonempty, valid mapping relation,
a present s in 1 through 255 and at least one record. Each record must be one
object with exactly one string `class` and one unsigned integer `code` equal to
s, with M(s) defined and equal to the class. Coverage of unrelated classes
remains R2's job. The caller supplies the command identity, real status and
complete failure records. The lint cannot establish provenance or notice a
record withheld by its caller.

### Invariants and provisional lemmas

- Projection preserves the graph. For every admitted pair, canonical
  decimal rendering and decoding recover its unique number. Copying each entry
  once and creating no others preserves both membership directions. A duplicate
  overwritten before validation would invalidate this argument.
- Coverage is exact. After considering any prefix of R the covered names
  are its declared targets. Extending by one pair adds only its target, so
  aliases cannot hide a missing class. Reordering valid pairs or adding a
  sibling cannot change missing names for this command.
- Agreement is pointwise. Matching the status chooses at most one target by
  key uniqueness. Requiring that target rules out crossed pairs, and status
  equality rules out another alias. Appending a bad record must invalidate a
  clean non-empty observation even if the first record matches.

These are reasoning targets, open to refinement. Trust the documented
interfaces of syn, Serde, the JSON deserializer, standard collections and the
host's process-status API. Exercise their actual use at each boundary. Use a
simple independent linear oracle over original pairs, exhaustive byte examples
and proptest for sampled ordering, projection and report properties. Do not
claim an unbounded proof. Direct lookup, set difference and record comparisons
need neither a bounded Kani state model nor a separate Verus model. Formatting
and process plumbing need executable evidence. If a custom unbounded
reconciliation algorithm becomes necessary, stop and re-plan its production
refinement and exhaustive Verus obligations before coding it. No proof
milestone, trusted bodies, assumptions or admissions are proposed.

## Interfaces and dependencies

Extend the existing `output(...)` group with repeatable
`exit_code(code = 5, class = "external_tool_failure")` alongside unchanged
`exit_class` declarations. Permit forward references across groups. Validate
after collection. Preserve the existing name grammar `[a-z][a-z0-9_]*`. Use
unsuffixed decimal literals 0 through 255 without separators or leading zeroes
except zero itself. Keep author order for classes and numeric order for emitted
codes. An example member of either output block follows.

```json
{
  "exit_codes": {
    "0": { "class": "done" },
    "2": { "class": "usage" },
    "5": { "class": "external_tool_failure" }
  }
}
```

Add an ordered `exit_codes` collection keyed by `u8` with a class record in
each schema owner. Use the existing re-export and conversion boundaries.
Missing and empty maps decode as empty and serialize omitted. Reject map `null`
on both surfaces as for `exit_classes`. Keep the existing outer block null
rules. Reject invalid key spellings, non-object entries and missing, repeated,
null or ill-typed class fields. Ignore unrelated future fields. Validate
decoded ASCII keys against their canonical decimal form. Use a Serde map
visitor on original input before a generic JSON value or map can collapse
duplicates, including escaped equivalents.
[RFC 8259 §4](https://www.rfc-editor.org/rfc/rfc8259#section-4) describes
divergent duplicate handling. Rejection here is a project decision.

Reject duplicate numbers, undeclared targets and mixed roles at derive time.
Leave incomplete coverage lintable. Structural decode errors fail at the
reader. Check semantic relationships again in policy for externally built
contexts. A manually built map cannot recover overwritten input. Document that
limitation. Old readers may ignore and lose additions on re-encoding. Update
exhaustive Rust literals with `exit_codes: Default::default()` and patterns with
`..` where appropriate. Match derive, facade and tool versions. Regenerate
without `--cache` or `--no-build` after external dependency changes outside the
package fingerprint.

In `cargo_orthohelp::policy::rules::exit_codes` propose these entry points. The
observation takes borrowed records so the checker owns no subprocess, buffer
accumulation or framing. Use the existing report and mode types.

```rust
pub fn check_exit_codes(context: &AgentContext, mode: PolicyMode) -> PolicyReport;
pub fn check_json_diagnostics(
    command: &AgentCommand,
    status: Option<i32>,
    records: &[&[u8]],
    mode: PolicyMode,
) -> PolicyReport;
```

Off returns the existing unevaluated empty report before parsing. Warn and deny
differ only in severity and counts. Use stable rule identifiers
`agent-native.output.exit-codes` and `agent-native.output.json-diagnostics`.
Keep locations absent. Report counts must match findings. Never include raw
diagnostics, untrusted field text, secrets or sensitive paths in messages.

## Plan of work and milestone acceptance

Use Red-Green-Refactor throughout. First run the relevant existing controls on
the implementation base. Add the named cases and record the precise missing
behaviour, implement the smallest change, then refactor and rerun. A build
error can identify a missing API but cannot demonstrate rejection of a wrong
result. The focused commands below use the logging functions in Concrete steps.
Run the full gate sequence there at **each** milestone.

### EP-M1 — publish the mapping (R1, R4)

Start with derive parser tables, then extend `OutputAttrs`, validated token
emission, schema records, re-exports and `map_output`. Reuse the current class
validation and span diagnostics. Split small modules by ownership before
crossing the file limit. Review all struct construction sites, including test
generators. Share only identical key validation within the schema owner crate.
Document any extracted helper's callers and limits.

Use `rstest` with `googletest` matchers for error variants and
`pretty_assertions` for full ordered comparisons. Test 0, 2, 5, 10 and 255,
aliases, out-of-order declarations and repeated output groups. Add trybuild
cases under `ortho_config/tests/ui/` for -1, 256, strings, repeated leaves,
duplicate codes across groups, unknown class and mixed roles. Check the
offending span and actionable text. In `docs_ir_output.rs` independently
exercise the public derive and facade, including a renamed crate path. Decode
raw IR and context bytes separately. Reject `"02"`, `"+2"`, repeated `"2"` and
`"\u0032"` as equivalent keys in one object, duplicate members and nulls.
Exercise absent blocks, empty maps, old payloads, future fields and
preservation of unknown stdout behaviour. Verify all 256 key round trips.

Extend `cargo-orthohelp/tests/agent_context_output_end_to_end.rs` using the
existing nested fixture. Give greet a complete declaration as above and
grant-access a different class for 5 plus an uncovered class. Leave an
undeclared sibling. Reuse existing classes where present. Compare generated
`--format ir` and `--format agent-context` artefacts and the latter's stdout in
both existing locales. Check unchanged meanings, class order, protected fields,
versions, human formats and no sibling inheritance. Pair focused `insta`
snapshots with semantic assertions. A dropped or renamed pair, including in
only one locale, must fail. Review each affected golden.

```sh
stage=m1
focused -p ortho_config_macros --lib exit_code
focused -p ortho_config --test docs_ir_output
focused -p ortho_config --lib exit_code
focused -p ortho_config --test compile_fail
focused -p cargo-orthohelp --lib exit_code
focused -p cargo-orthohelp --test golden_tests
focused -p cargo-orthohelp --test agent_context_output_end_to_end
```

Record the approved representation, constraints and reading L in a new numbered
ADR following the [style guide](../documentation-style-guide.md). Link from
both designs and the documentation index. Amend accepted ADRs only through the
documented process. Update the users' guide, maintained translations, migration
notes, developers' guide and repository layout for the new surface and tests.
End with a usable metadata producer and reader. Neither lint is claimed yet.

### EP-M2 — detect incomplete declarations (R2, R4)

Implement `check_exit_codes` beside `check_output`. Reuse report assembly. For
each occurrence report `exit_code_invalid` once for a malformed class list
(including duplicates), dangling target or mixed role. Otherwise emit
`exit_code_missing` once per uncovered name in declaration order. Sort stably
by command path, retaining equal-path occurrences. Give corrective guidance to
declare a mapping or correct the class. No findings for absent metadata.
Document that zero applicable commands establish no compliance.

Add `exit_codes.feature` in `cargo-orthohelp/tests/features/` and register
`rstest-bdd` steps through `tests/rstest_bdd.rs` and its support modules. Use
`exit_code` in scenario binding names. Exercise the generated context, plus
isolated tables for no map, only zero, aliases, a same-name sibling, invalid
hand-built contexts and all policy modes. Assert the exact missing set for the
entire fixture, including any legacy declarations. Compare snapshots for off,
warn and deny against independent counts and guidance. Test that the existing
output finding and configuration-only path do not change. For proptest generate
0–32 commands with repeated paths, permuted pairs, empty and partial
declarations and unrelated renderer fields. Compare the production results to
linear searches of the raw lists. Require explicit witnesses for clean and
uncovered inputs. Removing one mapping must uncover its target only if it was
the last alias. A global lookup or count-only implementation must fail.

```sh
stage=m2
focused -p cargo-orthohelp --lib exit_code
focused -p cargo-orthohelp --lib output
focused -p cargo-orthohelp --test rstest_bdd exit_code
focused -p cargo-orthohelp --test agent_context_output_end_to_end
focused -p cargo-orthohelp --test cli_dispatch
```

Document the opt-in rule in the component design and guides, including
warn-first adoption, adding mappings and switching to deny. The plateau
provides static coverage independently of any diagnostic evidence.

### EP-M3 — compare observed failures (R3, R4)

Add the second entry point using the same semantic validation. In enabled modes
first report one `json_diagnostic_uncheckable` for an absent, empty or invalid
taxonomy, absent, zero or out-of-range status, or no records. With a valid
nonempty map and usable observations, emit one finding per bad record in input
order with its one-based index. Use `json_diagnostic_invalid` for malformed
JSON or invalid fields and `json_diagnostic_mismatch` for a well-formed
disagreement or unmapped status. Parse each record directly into typed fields,
accepting extra localized message fields. Never narrow the status before
checking range. Preserve the difference between a signal and a process that
exited normally.

Add `json_diagnostic` scenarios to the same behavioural harness. Exercise
status 5 with `{"class":"external_tool_failure","code":5}`, then wrong class
alone, wrong number alone, a valid pair for 2 with status 5, a second alias
with the same class but wrong status, and a bad second record following a good
first. Check absent and duplicate fields, null, array, trailing JSON, invalid
UTF-8, numeric strings, floats, negative and oversized integers, status 261,
missing status, and zero records. Verify off skips malformed input. Include a
secret sentinel and assert it never reaches serialized findings. Generate
records against independent raw pairs with proptest. Changing only unrelated
localized text must leave the verdict unchanged.

In the existing end-to-end target use an independently scripted test child with
fixed output and exit choices, for example a checked-in Python fixture invoked
directly with argument vectors. Use the existing process helpers, closed stdin,
bounded capture and deadline, cleanup and child-only environment. No Cargo
build in the child. Feed actual `status.code()` and stderr records into the
public lint against the generated greet command. Require empty stdout, exact
record count and observed status before checking the report. Test a valid
document and a two-line failure whose second pair is wrong. On the latter
expect exactly one deny at index 2. A checker that reads only the first line or
compares only the class must fail. This checks an application consuming the
library. It makes no production framing claim.

```sh
stage=m3
focused -p cargo-orthohelp --lib json_diagnostic
focused -p cargo-orthohelp --test rstest_bdd json_diagnostic
focused -p cargo-orthohelp --test agent_context_output_end_to_end
focused -p cargo-orthohelp --test cli_dispatch
focused -p ortho_config --test documentation_examples_tests
focused -p ortho_config --test documentation_examples_rust_tests
record cargo test --workspace --all-features --doc
```

Finish the ADR and design links, guide examples, migration advice and
translation parity. Document the two independent checks and the evidence
callers must supply. Remove stale numeric deferrals from live documentation
only. Reconcile R1–R4 and earlier acceptance on the final candidate. Only after
evidence is complete mark the three 7.2.5 bullets and parent done, then
revalidate the final diff. Leave unrelated tasks and completed plans untouched.

## Concrete steps

Work from the repository root in Bash. Read `AGENTS.md`. Check
`git branch --show-current`, `git status --short --branch` and
`git log -1 --oneline`. Record the approved clean implementation tip as
`base=$(git rev-parse HEAD)` and retain that SHA across checkpoints. Reconcile
any intervening parent changes before proceeding.

Use a separate log per invocation. Run commands individually, inspecting
expected red failures before proceeding. The following focused runner asks Make
for the same flags as the warm-up without changing tracked files.

```bash
set -eo pipefail
stage=baseline
record() {
    local action log
    action="$stage-$1-$(date +%s%N)"
    log="/tmp/$action-$(get-project)-$(git branch --show-current | tr / -).out"
    "$@" 2>&1 | tee "$log"
}
focused() {
    record make --eval='taxonomy-test: ; $(GATE_RUSTFLAGS) $(CARGO) test --locked --offline --all-features $(ARGS)' \
        taxonomy-test ARGS="$*"
}
record make test-warmup-full
focused -p ortho_config --test docs_ir_output
focused -p cargo-orthohelp --lib output
focused -p cargo-orthohelp --test agent_context_output_end_to_end
focused -p cargo-orthohelp --test cli_dispatch
```

Keep the default warm-up features, flags, target and profile. Repeat
`record make test-warmup-full` before nested suites after relevant input
changes. Touch changed feature bindings to force recompilation. Confirm named
cases actually ran. A zero match, timeout, skipped build or unexpected failure
provides no acceptance. Capture red runs with `if record …` or `if focused …`
and preserve the failing status in the else branch.

Delegate the following sequence to the exclusive `scrutineer` runner at each
EP-M1 through EP-M3 boundary, using the current stage and logging above.

```bash
record make fmt
record make check-fmt
record make lint
record make test
record make markdownlint
record make nixie
record git diff --check "$base"
```

Expect zero from every gate. The Makefile formats Rust and Markdown, checks
rustfmt and pinned mdtablefix, then lints with rustdoc, Clippy, Whitaker and
Python docstring coverage. Test runs warm-up, localization boundary
preparation, locked fetch, all targets and features without fail-fast, then
Python tests. Rust doctests are separate. Markdown lint includes spelling, and
Nixie checks Mermaid. For this planning-only change use the formatting, format
check, Markdown, Nixie and diff checks only. Host setup, if needed, uses
`make check-build-tools` and provisioned Whitaker. Report missing Whitaker to
the owner for installation. No separate proof or manual platform run is
required.

## Tolerances (exception triggers)

Stage intended files before counting with `git diff --cached --numstat "$base"`
and `git diff --cached --name-only "$base"`. Count cumulative additions minus
deletions by whole file. Exclude only ExecPlans under `docs/execplans/`. Count
generated output by purpose. Stop before exceeding any independent limit. Spare
lines cannot transfer across categories.

- Code includes production, tests, executable scripts, snapshots, fixtures
  and build logic. Estimate 1,200 production and 3,800 test and fixture lines.
  Allow 6,000 net including 1,500 production for validation and malformed-input
  tests.
- Configuration includes manifests, lockfiles and declarative settings.
  Expect at most 30 lines of test dependency wiring. Allow 70 net for workspace
  propagation.
- Documentation includes all remaining prose, guides, ADR and translations.
  Estimate 800 lines and allow 1,200 net for translated examples and links.
  Allow 120 non-plan files overall for the comparable 96 plus the second
  observation boundary and controls.

Stop for a changed schema version, incompatible parent decision, additional
public entry point, runtime dependency, new process runner in production, proof
requirement or scope increase. Set status BLOCKED, log the evidence, options
and trade-offs, and await explicit owner direction.

## Risks

Duplicate keys can disappear on materialization. Test both direct readers and
bridge input with raw duplicates. If the bridge first constructs a generic
value, validate at its first decode boundary. Existing contexts may trigger new
findings. Keep the lint opt-in and preserve old rule snapshots. A valid static
map may mask absent evidence. Never synthesize observations from metadata. A
stale derive cache can hide changes. Compare fresh output before interpreting
any cached result.

## Validation and acceptance

At each plateau inspect the complete diff, test names, expected failures,
snapshots, size accounting, schema and public API against assigned R items.
Record any changed premise and revise dependent links before proceeding. Use
the existing workspace test dependencies. Add authorized assertion crates only
as dev-dependencies where missing. Consult
[dependency injection](../reliable-testing-in-rust-via-dependency-injection.md)
for `EnvSource` and `MapEnv` boundaries,
[fixture design](../rust-testing-with-rstest-fixtures.md) for shared cases,
[doctest guidance](../rust-doctest-dry-guide.md) for public examples and
[complexity guidance](../complexity-antipatterns-and-refactoring-strategies.md)
for keeping parsing, validation and reporting separate. Check
[dispatch](../clap-dispatch-and-ortho-config-integration.md), [localization](../cli-localization-design.md)
and [configuration design](../design.md) for unchanged caller contracts.

## Idempotence and recovery

Commit and push each gated milestone separately. Follow the repository's
checkpoint CI rules. Record the last green SHA, exact commands, logs, counts,
counterexamples and reviewed snapshot paths in this record or the pull request.
Restore seeded defects before gates. On failure retain logs, fix the cause and
repeat affected checks. Never accept snapshots wholesale. Revert dependent
commits newest first with `git revert`, revalidate and regenerate fresh
artefacts. Preserve shared history. Before removing R1 migrate any new derive
attributes back to names and meanings. A revert cannot restore fields lost
through an older reader.

## Progress

- [x] 2026-12-31 22:03 UTC. Confirmed branch, upstream and roadmap scope.
- [x] 2026-12-31 22:06 UTC. Completed Wyvern reconnaissance and applied
  community review of protocol, compatibility and verification.
- [x] 2027-01-01. Owner instructed implementation via `/goal`; recorded as
  approval of A1–A4 and this plan. Recorded implementation base
  `11e9069e18413e43995bf0cf2272c2d67928867c` and resolved the parent
  documentation drift (see Surprises & discoveries).
- [ ] EP-M1 mapping and compatibility evidence.
- [ ] EP-M2 coverage evidence.
- [ ] EP-M3 observed diagnostics and roadmap closure.

## Surprises & discoveries

Parent approval does not imply implementation. The inherited 7.1.4 tests
already exercise 2.2 while §12 awaits reconciliation. No existing class role
distinguishes successes. A valid alias can still contradict the observed status.

2027-01-01. Parent-irreversible documentation drift: the implementation base
carries `ORTHO_DOCS_IR_VERSION = "2.2"` (7.1.4 implementation commit
`e74cd02ac` is an ancestor of the base), while `cargo-orthohelp-design.md` §12
and `agent-native-cli-design.md` §8.2 still name `2.1`/`2.0` and the 7.1.4 and
7.2.4 plans (#815, #732) have not completed their own §12 reconciliation (`C7`
in 7.2.4's D19). Resolution under the owner's approval of A4 (reading L): this
item inherits the producer at `2.2`, never edits `ORTHO_DOCS_IR_VERSION`, keeps
`ORTHO_AGENT_CONTEXT_SCHEMA_VERSION` and `ORTHO_POLICY_REPORT_SCHEMA_VERSION` at
`"1"`, and cites §12/ADR-0003 for version policy in its ADR instead of
restating a version. §12's text belongs to the parent plans; this item only
removes its own stale numeric deferrals.

## Decision log

On 2026-12-31 the planning team proposed A1–A4. Community review replaced a
one-record check with a non-empty failure observation, added raw duplicate
tests and required separate Rust source migration evidence. The proof review
selected direct finite checks plus property and process tests.

On 2027-01-01 the owner approved the plan including A1–A4 and instructed
implementation. Working decisions taken under that approval:

- D1. Inherit `ORTHO_DOCS_IR_VERSION = "2.2"` without editing it (A4 reading
  L; `C2` of the parent D19). Agent context and policy report stay `"1"`.
- D2. Parser rejects duplicate numbers inside one command even when the same
  class/meaning repeats, because the map is keyed by `u8` and the reader
  rejects duplicate keys. Cross-group forward references are resolved after all
  `output(...)` groups are collected.
- D3. `exit_codes` uses `BTreeMap<u8, ExitCode>` in both schema owners so
  numeric key order is deterministic. Class order stays in `exit_classes`.
- D4. Decoders use a custom Serde map visitor on the original JSON input so
  `"2"`, `"02"`, `"+2"`, and `"\u0032"` are seen as distinct raw keys, each
  validated to be canonical decimal and duplicated detection happens before any
  map materialization.
- D5. The diagnostics checker parses each record into a typed struct with
  `#[serde(deny_unknown_fields)]` off (extra localized fields allowed) after
  rejecting duplicate `class`/`code` members via a map visitor pass over raw
  JSON bytes. `code` must be a non-negative integer that fits `u16` range check
  against 1..=255; floats and strings are rejected.
- D6. ADR number: on 2027-01-01 `main` ends at ADR-0038; open PRs claim
  ADR-0037 (#882) and ADR-0039 (#882). Next free number is ADR-0040.

## Artefacts and notes

Planning used `execplans`, `codegraph-mcp`, `rust-router`, `rust-verification`,
`kani`, `verus` and `firecrawl-mcp`. All requested skills were available.
Loading verifier guidance ran no proofs. Use the same skills when revisiting
tool selection. Review evidence belongs with its milestone, including the
candidate SHA and actual exit statuses.

## Outcomes & retrospective

Only the draft has been prepared. No implementation evidence or roadmap
completion is claimed. Update this section after each plateau with residual
gaps and any deviations accepted by the owner.

## Revision note

2026-12-31. Initial draft incorporates the parent version decision and
independent reviews. Implementation remains subject to A1–A4 and explicit
approval.
