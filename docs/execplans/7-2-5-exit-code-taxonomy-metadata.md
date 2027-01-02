# 7.2.5 Add exit-code taxonomy metadata

Status: APPROVED by the user on 2027-01-01, including A1–A4. Implementation
complete and locally gated; hosted CI, CodeScene and roadmap closure are
recorded below. Commit `52e7c4292` carried the D14 adapter repair (typed
records plus the JSON adapter), `141cb3e76` refreshed this plan, and the
ExecPlan completeness assessment on `141cb3e76` returned two defects (invalid
UTF-8 in ignored record fields; finding messages echoing the command path and
declared class) plus one identifier typo. The repair for those passed the full
local gate sequence (`/tmp/r8gate-*`) and was committed as `d0392c159`. A
follow-up assessment on `d0392c159` resolved both defects and closed the
Testing item but found one remaining message-contract discrepancy
(`wrong_code_message` still echoed the record's reported code); that repair
passed the full local gate sequence (`/tmp/r9gate-*`) and was committed as
`b686f44a3`, with this plan record refreshed after it. The whole-plan
completeness assessment follow-up on `3c44cfb68` resolved the reported-code
finding but raised one remaining in-scope safety issue: the static coverage
rule's messages echoed `command.path`, which a hand-built `AgentCommand` can
populate with a sensitive path. The D16 repair (static findings now identify a
command by its one-based position in command-path order, with path-sentinel
tests and the message contract reconciled) passed the full local gate sequence
(`/tmp/r10gate-*`) and was committed as `44183e2ea`. The whole-plan assessment
follow-up on `482742a27` accepted the path repair but found that static
`exit_code_invalid` findings still echoed an undeclared code target: a dangling
target, and a class shared by code `0` and a positive code. The D17 repair
removes both echoes (undeclared targets are reported generically; a mixed-role
class is named only when the command declares it and the name matches the
grammar) and adds serialized-report sentinel tests for both paths. The D17
repair passed the full local gate sequence (`/tmp/r11gate-*`) and was committed
as `844cdf587`. Hosted CI is being dispatched for that head (on the branch ref,
because `pull_request` workflows did not fire for these pushes), the whole-plan
completeness assessment is being re-requested, and merge remains pending.

Branch: `7-2-5-exit-code-taxonomy-metadata`

Implementation base: `11e9069e18413e43995bf0cf2272c2d67928867c` (approved
planning tip; stacks on `7-2-4-json-mode-stream-contract` at `f9ad64a0e`, which
stacks on `7-1-4-record-clap-possible-values-in-ir` at `9fe2fd767`). The stack
below was later rewritten and this branch was restacked onto `ce715553e` (see
Surprises & discoveries).

This execution plan (ExecPlan) is a living document. Update the progress,
decisions, risks, evidence, trace links and outcomes at every checkpoint.

## Purpose / big picture

An agent should be able to look up status 5 for one command, discover
`external_tool_failure`, and detect a diagnostic that instead blames usage.
Today an author can explain a class but cannot associate it with a number.
Provide that association, a lint for incomplete declarations and a separate
lint for actual JSON failure records. A static check cannot establish what an
application wrote. Keep the two results distinguishable.

Historical note: the planning draft changed only this file and left
[roadmap 7.2.5](../roadmap.md) open. The plan is now approved and implemented
in this PR; roadmap 7.2.5 and its three sub-items are ticked under the amended
decision D12.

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
exact action is “Approve 7.2.5 including A1–A4 and proceed”. The owner gave
that approval on 2027-01-01, including A1–A4, and implementation followed. No
owner-only installation or execution is anticipated.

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
    records: &[DiagnosticRecord],
    mode: PolicyMode,
) -> PolicyReport;
```

Revision note (2027-01-01, decision D14): the approved sketch originally typed
the records as `&[&[u8]]` and parsed JSON inside the rule. The hosted
CodeRabbit "Domain Architecture" pre-merge check requires serialization formats
to stay out of the domain layer, so the signature now takes typed
`DiagnosticRecord` values and the JSON wire contract moves to the
`cargo_orthohelp::diagnostic_records::parse_record` adapter; the behaviour and
report codes are unchanged.

Off returns the existing unevaluated empty report before parsing. Warn and deny
differ only in severity and counts. Use stable rule identifiers
`agent-native.output.exit-codes` and `agent-native.output.json-diagnostics`.
Keep locations absent. Report counts must match findings. Observed-diagnostic
messages never include raw diagnostics, untrusted field text, secrets or
sensitive paths. Static coverage findings may name the declared class they
report, but only after its name matches the protocol grammar `[a-z][a-z0-9_]*`,
and they identify the command by its one-based position in command-path order
rather than echoing the command path, which a hand-built `AgentCommand` can
populate with a sensitive value (decision D16). They never name an undeclared
code target: such a target has not passed the declared-name gate and a
hand-built context can put sensitive text there (decision D17).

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
order with its one-based index. Use `json_diagnostic_invalid` for a record the
adapter marked `Malformed` and `json_diagnostic_mismatch` for a parsed
disagreement or unmapped status. Translate each framed record through the
`diagnostic_records::parse_record` adapter into typed fields, accepting extra
localized message fields; the rule itself parses no JSON. Never narrow the
status before checking range. Preserve the difference between a signal and a
process that exited normally.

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
Nixie checks Mermaid. The planning-only change ran only the formatting, format
check, Markdown, Nixie and diff checks; the implementation change runs the full
sequence above. Host setup, if needed, uses `make check-build-tools` and
provisioned Whitaker. Report missing Whitaker to the owner for installation. No
separate proof or manual platform run is required.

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
- [x] EP-M1 mapping and compatibility evidence. Delivered: parser, emission,
  shared key decoder, both schema owners, bridge mapping and first-boundary
  validation, fixture extension, ADR-0041 (renumbered from 0040) with the
  ADR-0023 amendment, design and guide updates, migration notes, changelog,
  repository layout, focused parser/IR/context/bridge tests, and UI fixtures.
  Focused evidence on 2027-01-01: `ortho_config_macros --lib exit_code` passes
  (22 passed, plus `--lib output` 54 passed);
  `ortho_config --test docs_ir_output` passes (41 passed);
  `ortho_config --lib exit_code` passes (15 passed);
  `ortho_config --test compile_fail` passes with generated `.stderr` for the
  seven new UI fixtures; `cargo-orthohelp --lib` passes (818 passed, including
  the new bridge/schema/context cases); `cargo-orthohelp --test golden_tests`
  passes (65 passed after the stale bridge marker was cleared and the one
  queue-timed-out case rerun); snapshots were inspected and accepted. No
  maintained guide translations exist in this repository, so translation parity
  has no files to update.
- [x] EP-M2 coverage evidence. Delivered: `check_exit_codes`, unit table,
  invalid-shape and ordering controls, off/warn/deny snapshots, properties and
  oracle, `exit_codes.feature`, generated-context scenarios, and the users',
  developers', API, component and check-gen guides. Focused evidence:
  `cargo-orthohelp --lib exit_code` passes (75 passed); the generated off, warn
  and deny snapshots were inspected; `rstest_bdd` passes for `exit_codes` (13
  in-process) and `exit_codes_generated` (3 generated-context scenarios); the
  full gate sequence and CodeScene re-gate are recorded below.
- [x] Gate repair 2027-01-01. The first full gate sequence passed `make fmt`
  and `make check-fmt` and failed `make lint` at `lint-clippy` on three denials
  in `ortho_config_macros`: `doc_markdown` for `BTreeMap` at
  `derive/generate/docs/output.rs:57` and `clippy::shadow_reuse` for `code` and
  `output` in `derive/parse/output_exit_code.rs:54,145`. Fixed by adding
  backticks and renaming the bindings to `code_value` and `parsed_output`, then
  re-gated from step 1 on the frozen candidate (see the frozen-candidate entry
  below).
- [x] Lint repair 2027-01-01. Successive `make lint` runs unmasked further
  Clippy denials: module layout (`exit_codes/mod.rs`), nesting, shadowing,
  const fns, `Default::default()` trait access, `or_fun_call`, `for_kv_map`,
  collapsible `if`, `format!` named arguments, `panic_in_result_fn` in new
  BDD/result-returning tests (fixed as errors through shared
  `step_assertions::require`), raw-string hashes, `err().expect()`,
  `needless_pass_by_value`, and `mixed_attributes_style`. Three test/fixture
  derive sites also needed the self-guarding reasoned `#[allow]` of
  `clippy::allow_attributes` and `clippy::duplicated_attributes` (recorded
  under the beta Clippy repair entry below), because Clippy keys repeated
  non-string derive-helper members by name (upstream false positive
  [rust-lang/rust-clippy#13238](https://github.com/rust-lang/rust-clippy/issues/13238)).
  Focused Clippy on the three implementation crates and full
  `make lint-clippy` both exit 0. Whitaker unmasked two `bumpy-road-function`
  findings (`visit_map` and `collect_class_list_defects`), fixed by extracting
  helpers, and then a missing module inner doc comment in the renamed-crate
  test after the `mixed_attributes_style` change; `make lint-whitaker` exits 0
  on this candidate. `make docstring-coverage` failed at 99.9% because the
  scripted Python child lacked a `main` docstring, now added; the stage then
  reports 100.0% and exits 0. The seven-step sequence was re-run from step 1 on
  the frozen candidate (entries below).
- [x] EP-M3 observed diagnostics. Delivered: `check_json_diagnostics`, typed
  failure-record parser, uncheckable cases, malformed-shape table, snapshots,
  properties, `json_diagnostics.feature`, scripted-child end-to-end test, and
  guide examples. Focused evidence: `cargo-orthohelp --lib json_diagnostic`
  passes with generated snapshots inspected; `rstest_bdd` passes for
  `json_diagnostics` (17 scenarios); `agent_context_output_end_to_end` passes
  the scripted-child evidence plus the locale-independence case; the Rust
  guide-example harness passes (66 passed, 13 ignored) and the
  `cargo-orthohelp` plus `ortho_config` doctests pass (48 and 105 passed,
  including both new rule doctests). Roadmap 7.2.5 closure was taken under the
  amended D12 (see Decision log).
- [ ] Merged PR. Hosted CI on the restacked head `f20b0f03e` is green (entry
  below); review convergence, readiness and merge remain.
- [x] 2027-01-01. Frozen-candidate gate sequence on HEAD
  `be84a5525561fc18668c343235dd000e0815a938` plus the 90-entry working tree
  (fingerprint identical before and after): `make fmt` exit 0 (16 s, no churn);
  `make check-fmt` exit 0 (3 s); `make lint` exit 0 (183 s: rustdoc, Clippy,
  Whitaker, docstring coverage 100.0%); `make markdownlint` exit 0 (15 s,
  spellcheck clean); `make nixie` exit 0 (4 s); `git diff --check 11e9069e…`
  exit 0. Logs
  `/tmp/m1gate-final-{fmt-01,check-fmt-02,lint-03,markdownlint-05,nixie-06,diffcheck-07}-…out`,
  exit table `/tmp/m1gate-exitcodes-final.txt`.
- [ ] `make test` verdict. The single target never returned its own exit code
  locally: the harness's 2-hour background cap killed it twice (first run, 30
  min cap, 6 passing result lines; second run, 2 h cap, 148 `test result:`
  lines all `ok`, 0 failures, killed inside the `ortho_l10n` boundary binary
  with 67 boundary tests passed, 11 ignored and 5 still running:
  `consumer::workspace_mixed_consumer_builds_and_tests`,
  `consumer::every_packaged_consumer_shape_builds_and_tests`,
  `closure::no_forbidden_package_appears_in_a_workspace_runtime_consumer`,
  `boundary::fixture_cargo::process::serialization_probe_tests::concurrent_runs_are_serialized`,
  `closure::negative_controls_reject_every_injected_edge::injection_2_Injection__BuildClap`).
  Compile admission stayed at capacity 4 / held 4 / healthy with roughly
  60–110 waiting requests host-wide; boundary-prepare alone took 3024 s in the
  first capped run and 340 s warm. Coverage was assembled from the capped run
  plus three green steps on the same frozen candidate: `make test-scripts`
  (pytest) exit 0, 134 s, 221 passed, 22 skipped; the `ortho_config`
  `compile_fail` and `boolean_cli_trybuild` tests (locked, all targets and
  features, `--no-fail-fast`, under `GATE_RUSTFLAGS`) exit 0, 2200 s, 104
  result lines, 1937 passed, 0 failed (`tests/trybuild/yaml_options.rs` and the
  seven new `output_exit_code_*` UI cases included);
  `cargo test --locked --workspace --all-features --doc` under `GATE_RUSTFLAGS`
  exit 0, 329 s, 10 doc-test binaries, 193 passed, 0 failed (both new rule
  doctests included, closing the gap created by the `exit_codes.rs` →
  `exit_codes/mod.rs` move, because doctests are outside both `make test` and
  `make lint`). Of the 143 non-build workspace test targets the capped run
  executed 134; the five fixture libs it did not run (`orthohelp_fixture`, four
  `orthohelp_policy_*_fixture`) have no `#[test]` bodies and are exercised
  through their consumers. Logs
  `/tmp/m2gate-{test-01.KILLED-AT-2H,trybuild-02a.KILLED-30MIN,test-scripts-02b,trybuild-02c,doc-03}-…out`,
  exit table `/tmp/m2gate-exitcodes.txt`. Hosted `build-test` remains the
  arbiter.
- [x] 2027-01-01. Milestone CodeRabbit CLI review (round 1): CLI
  `1.20261221.1`,
  `coderabbit review --agent --committed --base-commit
  f9ad64a0ec0f96e19476973e190f42a522317f2f`,
  completed in 264 s over 97 files (base
  `f9ad64a0ec0f96e19476973e190f42a522317f2f`, head
  `17b502b176881b23454e73febadcf9055b598ed4`). Two minor findings, both valid
  and repaired: the `check_exit_codes` doctest assertions lacked custom
  diagnostic messages, and ADR-0041's technical requirement forbade field text
  in every finding while the static rule must name the uncovered class (now
  scoped to observed-diagnostic findings). Repair gates on the two-file
  worktree delta: `make fmt`, `make check-fmt`, `make lint` (2418 s, all three
  stages), `make markdownlint`, `make nixie`, the workspace doctests (193
  passed, including the repaired `check_exit_codes` doctest) and
  `git diff --check 11e9069e…` all exit 0 (logs `/tmp/r1gate-*`).
- [x] 2027-01-01. Advisory beta Clippy repair. The hosted `clippy-beta` lane
  failed on both platforms at `tests/fixtures/orthohelp_fixture/src/lib.rs:172`:
  `this lint expectation is unfulfilled` for
  `#[expect(clippy::duplicated_attributes)]`. The pinned nightly still reports
  the false positive, while beta 1.101 narrowed the lint to lint-level
  attributes only, so an `expect` cannot satisfy both. The first attempt, a
  reasoned `#[allow(clippy::duplicated_attributes)]` guarded by a sibling
  `#[expect(clippy::allow_attributes)]`, was rejected by the pinned nightly's
  `make lint` with `#[allow] attribute found`; a `clippy-driver` probe shows
  the sibling `expect` stops being honoured once the item also carries a
  derive. The working shape is one self-guarding attribute that allows
  `clippy::allow_attributes` and `clippy::duplicated_attributes` together with
  a reason; `clippy-driver` probes with `-D warnings` and the command-line
  workspace lint flags accept it on `cargo +beta` (1.101.0-beta.1),
  `nightly-2026-10-16` and `nightly-2026-05-28`. Applied to the three sites.
  Re-gate `/tmp/r3gate-*` on the six-file worktree (HEAD `17b502b1`):
  `make fmt` exit 0 (13 s); `make check-fmt` exit 0 (3 s); beta parity
  `CARGO="cargo +beta" BUILD_STANDARD=0 make lint-clippy` exit 0 (1550 s, all
  changed crates reached, no `allow_attributes` or `duplicated_attributes`
  diagnostics); pinned `make lint` exit 0 (235 s, docstring coverage 100.0%);
  `make markdownlint` exit 0 (17 s); `make nixie` exit 0 (3 s);
  `git diff --check 11e9069e…` exit 0; worktree fingerprint unchanged. The
  focused test step (the `docs_ir_output` and `golden_tests` binaries under
  `GATE_RUSTFLAGS`) failed at exit 101: `docs_ir_output` passed 41/41, while
  seven `cargo-orthohelp` agent-context cases hit the 480 s command deadline
  waiting behind 50–55 compile-slot requests and one redaction case found the
  stale `target/orthohelp-bridge-build.in-progress` marker their killed
  children left (owner pid gone; marker removed). The same seven cases and the
  redaction case passed in the `m2gate` full run on HEAD `17b502b1` before the
  attribute-only repair, so the failure is load-bound, not a defect; hosted
  `build-test` remains the arbiter.
- [x] 2027-01-01. Milestone CodeRabbit CLI review (round 2): CLI
  `1.20261221.1`,
  `coderabbit review --agent --committed --base-commit
  f9ad64a0ec0f96e19476973e190f42a522317f2f`,
  completed in 136 s over the six repaired files (base
  `f9ad64a0ec0f96e19476973e190f42a522317f2f`, head
  `c037fbdfffb3d03f05f15461d1be446d33784ec0`). Both round-1 findings are
  confirmed resolved. One new minor finding: replace the three self-guarding
  `#[allow(clippy::allow_attributes, clippy::duplicated_attributes, …)]`
  declarations with a toolchain-scoped item-level expectation, citing a path
  instruction that `#[allow]` is forbidden. Disposition: rebutted with evidence.
  `AGENTS.md` forbids blanket allowances, not a reasoned item-scoped `allow`;
  no cfg or `cfg_attr` key distinguishes compiler versions, so a
  toolchain-scoped expectation cannot be written; both `expect` forms were
  probed and fail one of the two toolchains (the pinned nightly reports the
  false positive, beta 1.101 reports the expectation as unfulfilled); the
  repository already relies on the same reasoned item-scoped `allow` shape
  where an expectation is unfulfillable (for example
  `ortho_config_macros/src/derive/load_impl_entry.rs`). The finding is a policy
  disagreement with a correct, gated workaround; the reason text records the
  two-toolchain constraint.
- [x] 2027-01-01. CodeScene remediation. Hosted CodeScene reported two
  critical `Bumpy Road Ahead` findings (`json_diagnostics.rs`,
  `exit_codes_proptests_support.rs`) and ten advisory findings across seven
  files (code duplication, complex method, complex conditional, string-heavy
  arguments, large method), and local `cs delta f9ad64a0… HEAD` (CLI 1.0.67)
  reproduced the same set. All were refactored rather than suppressed:
  `check_json_diagnostics` delegates to `observation_findings` and
  `check_records`; `oracle_for_output` is split into `oracle_class_defects`,
  `oracle_code_defects` and `oracle_missing_classes`; `set_once_lit` and
  `set_once` share `store_once`; `output_assertions` collapses the four
  per-command assertions into `assert_fixture_outputs` over a `CommandRef` and
  `DocumentShape`; the two bridge invalid-JSON cases and the two
  contradictory-taxonomy cases become `rstest` tables; the generated-context
  and policy step modules gain `stored_report`, `require_missing_finding_shape`
  and `declare_command` helpers. One repository rule set is added to
  `.codescene/code-health-rules.json` for `exit_codes_policy.rs`'s string
  capture parameters, matching the existing test-fixture rule sets. `cs delta`
  now reports zero findings on the worktree. Re-gate `/tmp/r6gate-*` on the
  11-file worktree (HEAD `c037fbdff`, fingerprint `100be064…` unchanged):
  `make check-fmt`, pinned `make lint` (394 s, docstring 100.0%), beta parity
  `lint-clippy` (293 s), `make markdownlint`, `make nixie`, `cs delta` (no
  output) and `cs rules-config validate` (6 rule sets), the
  `ortho_config_macros`, `docs_ir_output`, `cargo-orthohelp --lib` and
  `agent_context_output_end_to_end` plus `rstest_bdd` test binaries (814
  passed, 0 failed), and `git diff --check` all exit 0 (logs `/tmp/r6gate-*`).
- [x] 2027-01-01. Review repair validation (D14 adapter split and the CodeRabbit
  warning fixes) on top of HEAD `f20b0f03e` with the 23-entry working tree (20
  modified, one staged deletion and two untracked files). The first gate round,
  `/tmp/r7gate-*`, passed `make check-fmt` (5 s) and `make lint` (2314 s,
  docstring coverage 100.0%) and failed `make markdownlint` only in its chained
  spellcheck stage on two prose `behavior` spellings in this ExecPlan. After
  fixing both, the resumed round `/tmp/r7bgate-*` passed markdownlint, nixie,
  the `cargo-orthohelp` lib suite (823 passed), the `rstest_bdd`
  `exit_code`/`json_diagnostic` filter (33 passed, 72 filtered),
  `agent_context_output_end_to_end` (29 passed) and
  `documentation_examples_tests` (18 passed), then failed
  `documentation_examples_rust_tests` at 65 passed, 1 failed: the API guide's
  `api-guide-exit-diagnostics-policy` tested example reused an owned
  `DiagnosticRecord` in two `check_json_diagnostics` calls (`E0382`, a direct
  consequence of the D14 signature change). After rewriting that example to call
  `parse_record` inline at each call site, the final round `/tmp/r7cgate-*`
  passed `documentation_examples_rust_tests` (66 passed, 13 ignored), the
  workspace doctests (195 passed, 0 failed), `cs delta` (zero findings) and
  `cs rules-config validate` (code health config valid, 6 rule sets) and
  `git diff --check ce715553e37a1614d010b6f01026733769754e82` (empty). Gates
  1–5d were carried over because the only later change was one Markdown code
  block and both `mdtablefix --check` (151 files unchanged) and
  `markdownlint-cli2` re-checked it directly. Working-tree fingerprints were
  byte-identical before and after the final round, and no gate wrote anything.
- [x] 2027-01-01. ExecPlan completeness assessment (whole approved plan) on
  head `141cb3e76` (comment 8291577629). Verdict: not yet complete. Two
  correctness and safety defects were raised plus one Testing follow-up (the
  `uncoveres` identifier in `exit_codes_proptests.rs`). Finding 1: the JSON
  adapter must reject invalid UTF-8 anywhere in a framed record, including
  ignored and nested fields, because `serde_json` skips `IgnoredAny` strings
  without validating their UTF-8. Finding 2: observed-diagnostic finding
  messages must not echo the command path or the declared class name, which a
  hand-built context can populate with sensitive text. Repair on the working
  tree: `diagnostic_records::parse_record` now validates the whole record as
  UTF-8 before parsing; the observed rule's messages name only the one-based
  index, the observed status and the expected class relation (command path and
  declared class removed); the unit table and the BDD feature gained ignored
  and nested invalid UTF-8 cases (15 malformed shapes); a new
  `json_diagnostics_message_tests` module sends sentinels through the path and
  declared class in every finding category and asserts they never appear in the
  serialized report; the snapshots were refreshed for the shorter messages; and
  the `uncoveres` identifier was renamed to `uncovers`. Docs (users' guide, API
  guide, developers' guide, ADR-0041) were updated for both changes. Full local
  gate sequence `/tmp/r8gate-*` on HEAD `141cb3e76` plus this 15-path working
  tree (fingerprints byte-identical before and after): `make check-fmt` 0 (6 s);
  `make lint` 0 (3277 s: rustdoc, Clippy `-D warnings`, Whitaker, docstring
  coverage 100.0%); `make markdownlint` 0 (15 s, spellcheck clean);
  `make nixie` 0 (2 s); `cargo-orthohelp --lib` 0 (834 passed, 0 failed);
  `rstest_bdd -- exit_code json_diagnostic` 0 (33 passed, 72 filtered);
  `agent_context_output_end_to_end` 0 (29 passed);
  `documentation_examples_tests` 0 (18 passed);
  `documentation_examples_rust_tests` 0 (66 passed, 13 ignored); workspace
  doctests 0 (195 passed, 0 failed); `cs delta` 0 (zero findings) and
  `cs rules-config validate` 0 (valid, 6 rule sets);
  `git diff --check ce715553e37a1614d010b6f01026733769754e82` 0 (empty). That
  repair is committed as `d0392c159`.
- [x] 2027-01-02. Follow-up on the whole-plan completeness assessment, issued
  on head `d0392c159` (comment 8294673970). Verdict: the two defects are
  resolved and the Testing follow-up is closed, but the assessment does not
  clear yet: `wrong_code_message` still echoed the record's reported code,
  conflicting with D15's "index, observed status and expected relation only"
  message contract. Repair: `wrong_code_message` now takes only the observed
  status and record index, and the new
  `wrong_code_finding_never_echoes_the_reported_code` unit test asserts the
  reported code never appears in the message. Full local gate sequence
  `/tmp/r9gate-*` on HEAD `d0392c159` plus this 3-path working tree
  (fingerprints byte-identical before and after): `make check-fmt` 0 (3 s);
  `make lint` 0 (313 s: rustdoc, Clippy `-D warnings`, Whitaker, docstring
  coverage 100.0%); `make markdownlint` 0 (14 s, spellcheck clean);
  `make nixie` 0 (2 s); `cargo-orthohelp --lib` 0 (835 passed, 0 failed);
  `rstest_bdd -- exit_code json_diagnostic` 0 (33 passed, 72 filtered);
  `agent_context_output_end_to_end` 0 (29 passed);
  `documentation_examples_tests` 0 (18 passed);
  `documentation_examples_rust_tests` 0 (66 passed, 13 ignored); workspace
  doctests 0 (195 passed, 0 failed); `cs delta` 0 (zero findings) and
  `cs rules-config validate` 0 (valid, 6 rule sets);
  `git diff --check ce715553e37a1614d010b6f01026733769754e82` 0 (empty).
  Committed as `b686f44a3`.
- [x] 2027-01-02. Whole-plan completeness assessment follow-up, issued on head
  `3c44cfb68` (comment 8296293950). Verdict: the reported-code repair is
  accepted, but the assessment does not clear: the static coverage rule's
  `exit_code_invalid` and `exit_code_missing` messages copy `command.path`,
  which a hand-built `AgentCommand` can populate with a sensitive path; the
  assessment asked for a safe representation of the path, preserved occurrence
  ordering and serialized-report sentinel tests, and to reconcile the
  class-name distinction with ADR-0041. Repair (decision D16): the static rule
  identifies a command by its one-based position in command-path order ("the
  command at position N in command-path order") and never echoes the path; the
  new `exit_codes/message_tests` module asserts path sentinels never reach
  serialized findings for both categories, for equal-path siblings and for
  path-order ordinals; the property oracle, BDD generated-context step,
  snapshots, ExecPlan contract, ADR-0041, users' guide, API guide, developers'
  guide and agent-native design were updated. Full local gate sequence
  `/tmp/r10gate-*` on HEAD `3c44cfb68` plus this 13-path working tree
  (fingerprints byte-identical before and after, porcelain 13 before and after):
  `make check-fmt` 0 (5 s); `make lint` 0 (3024 s: rustdoc, Clippy
  `-D warnings`, Whitaker, docstring coverage 1563/1563 = 100.0%);
  `make markdownlint` 0 (19 s, spellcheck clean); `make nixie` 0 (1 s);
  `cargo-orthohelp --lib` 0 (840 passed, 0 failed);
  `rstest_bdd -- exit_code json_diagnostic` 0 (33 passed, 72 filtered);
  `agent_context_output_end_to_end` 0 (29 passed);
  `documentation_examples_tests` 0 (18 passed);
  `documentation_examples_rust_tests` 0 (66 passed, 13 ignored); workspace
  doctests 0 (195 passed, 0 failed); `cs delta` 0 (zero findings) and
  `cs rules-config validate` 0 (valid, 6 rule sets);
  `git diff --check ce715553e37a1614d010b6f01026733769754e82` 0 (empty).
  Committed as `44183e2ea`.
- [x] 2027-01-02. Whole-plan completeness assessment follow-up, issued on head
  `482742a27` (comment 8299988468). Verdict: the static path-disclosure repair
  is accepted, but the assessment does not clear:
  `collect_dangling_target_defects` copies a grammar-valid undeclared target
  into `exit_code_invalid`, and `collect_mixed_role_defects` can copy an
  undeclared target shared by code `0` and a positive code; ADR-0041 permits
  naming only a grammar-valid *declared* class. Repair (decision D17): both
  collectors describe an undeclared target generically ("code N targets an
  undeclared class", "a class is mapped by both success code 0 and a failure
  code"); a mixed-role class is named only when the command declares it and the
  name matches the grammar; `exit_codes/message_tests` gained serialized-report
  sentinel cases for a grammar-valid dangling target and for an undeclared
  mixed-role target, and the existing dangling-target assertions no longer
  expect the target name. The ExecPlan contract, ADR-0041, agent-native design,
  API guide, developers' guide and users' guide record that undeclared targets
  are never echoed. Full local gate sequence `/tmp/r11gate-*` on HEAD
  `482742a27` plus this 10-path working tree (fingerprints byte-identical
  before and after, porcelain 10 before and after): `make check-fmt` 0 (6 s);
  `make lint` 0 (445 s: rustdoc, Clippy `-D warnings`, Whitaker, docstring
  coverage 1563/1563 = 100.0%); `make markdownlint` 0 (29 s, spellcheck clean);
  `make nixie` 0 (3 s); `cargo-orthohelp --lib` 0 (842 passed, 0 failed);
  `rstest_bdd -- exit_code json_diagnostic` 0 (33 passed, 72 filtered);
  `agent_context_output_end_to_end` 0 (29 passed);
  `ortho_config --test documentation_examples_tests` 0 (18 passed);
  `ortho_config --test documentation_examples_rust_tests` 0 (66 passed, 13
  ignored); workspace doctests 0 (195 passed, 0 failed, 67 ignored); `cs delta`
  0 (zero findings) and `cs rules-config validate` 0 (valid, 6 rule sets);
  `git diff --check ce715553e37a1614d010b6f01026733769754e82` 0 (empty).
  Committed as `844cdf587`.
- [ ] Milestone CLI review, merged PR, roadmap closure. Pending.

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

2027-01-01. The stack below moved mid-review. PR #815 (7.1.4) and PR #732
(7.2.4) were rewritten onto newer history; the 7.2.4 tip moved from `f9ad64a0e`
to `ce715553e`, which made PR #912 conflict (`DIRTY`) against its base. The
five exclusive commits were replayed with
`git rebase --merge --onto ce715553e f9ad64a0e`, preserving recovery refs
`refs/backup/7-2-5-pre-restack/*` and `restack/7-2-5-pre-restack`. Only
`docs/contents.md` conflicted: the rewritten base carries 7.1.4's ADR-0040
(`adr-0040-record-visible-clap-choices.md`), so both ADR-0040 entries would
have coexisted. Under the documentation style guide's duplicate-number rule the
later record (this item's, which first appears later in shared history) was
renumbered to ADR-0041 with a banner and every inbound link updated. The
replayed series is `059395f98`, `20a381aec`, `c61afe3d8`, `52c1541ec`,
`a89371d44`; `git range-diff` shows only the `docs/contents.md` context change.

2027-01-01. Host compile admission is heavily saturated (capacity 4, held 4,
healthy, 40–130+ queued requests). `make test-warmup-full` ran for over an hour
before its first nested trybuild compile resumed; a cold `ortho_config` test
compile took 26m10s. Warmup failures observed so far are queue-deadline timeouts
(`compile_time::must_use_compile_tests` trybuild child at 900s, seven golden
agent-context cases at 480s) and a stale
`target/orthohelp-bridge-build.in-progress` marker left by an earlier
interrupted run (owner pid confirmed gone and the marker removed after
checking). Do not treat these as code defects without rerunning on a quiet
queue. The `r3gate` focused `golden_tests` step reproduced the deadline failure
on the repaired tree: the bridge invocation directories under
`target/orthohelp/v1-*` were cold, so the nested Cargo waited 480 s behind
50–55 compile-slot requests and left a fresh marker, which the redaction case
then reported. The marker is a knock-on of the timeout, not an independent
defect, and the same cases passed in the full `m2gate` run.

2027-01-01. Clippy gate repair: the first `make lint` pass denied `BTreeMap`
for missing doc backticks and two `shadow_reuse` bindings in
`output_exit_code.rs`. The fixes landed after the lint log, so that gate run
cannot certify the repaired tree; a full sequential re-run is required on the
frozen candidate. Freeze the tree before dispatching gates: an edit between
gate steps invalidates the earlier certificates.

2027-01-01. Two false-positive classes needed item-scoped handling. Clippy's
`duplicated_attributes` keys repeated non-string derive-helper members by their
bare name, so `exit_code(code = 5, class = "...")` and
`exit_code(code = 0, class = "...")` collide; upstream issue
[rust-lang/rust-clippy#13238](https://github.com/rust-lang/rust-clippy/issues/13238)
records the same case for other macros. Three test and fixture derive sites
carry an item-scoped `#[expect(clippy::duplicated_attributes, reason = "...")]`
naming the upstream issue. Whitaker's `bumpy-road-function` also counts a
`match` inside a `while` as two clusters, so member reading moved into a helper
(`fill_member`) and the class-list defect messages into helpers to keep the
cluster count below the threshold. `panic_in_result_fn` is handled by returning
errors through the shared `step_assertions::require` and a local
`rejection_message` helper, not by suppressing the lint.

2027-01-01. Frozen-candidate `make test` verdict: host saturation (compile
admission capacity 4, held 4, healthy, 60–110 waiting requests) held
`make test` past the harness's 2-hour background cap twice, both times with
every observed `test result:` line `ok` and zero failures. The scrutineer
refused `setsid` detachment (its operating rules require session-managed
processes) and used the harness's background mode; a foreground command
converted to background gets a 30-minute cap. The missing coverage was closed
by separate green steps on the same frozen candidate (`make test-scripts`, the
`ortho_config` trybuild pair under `GATE_RUSTFLAGS`, and the workspace
doctests) rather than by editing the gates or raising the in-repo budgets. The
`ortho_l10n` boundary binary is the only suite without a complete local
verdict: 67 of its 72 non-ignored contracts passed and five were still running
at the cap, all waiting on nested Cargo builds under the same admission queue.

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
- D5. The diagnostics adapter
  (`cargo_orthohelp::diagnostic_records::parse_record`) parses each framed
  record into a typed struct with `#[serde(deny_unknown_fields)]` off (extra
  localized fields allowed) after rejecting duplicate `class`/`code` members
  via a map visitor pass over raw JSON bytes. `code` must be an unsigned byte
  (`u8`, so 0..=255); floats and strings are rejected. Amended 2027-01-01 by
  D14: the parsing moved out of the policy rule into this adapter.
- D6. ADR number: on 2027-01-01 `main` ends at ADR-0038; open PRs claim
  ADR-0037 (#882) and ADR-0039 (#882). Next free number is ADR-0040. Renumbered
  at restack, same day: the lower stack layer (7.1.4, #815) landed
  `adr-0040-record-visible-clap-choices.md` first in shared history, so under
  the documentation style guide's duplicate-number rule this record became
  ADR-0041, with the banner and every inbound link updated.
- D7. The bridge's first decode boundary (`render_bridge_json`) parses the
  bytes as `DocMetadata` before materializing a generic `Value`, so a raw
  duplicate `exit_codes` key fails there instead of being overwritten (Risks,
  "If the bridge first constructs a generic value, validate at its first decode
  boundary").
- D8. Shared key validation lives in the private crate-internal
  `ortho_config::exit_code_map` helper, wired into each owner's field by
  `deserialize_with`; each owner keeps its own `ExitCode` record (ADR-0003).
- D9. The `exit_code(...)` grammar is parsed in
  `derive/parse/output_exit_code.rs` because `output_attrs.rs` and
  `struct_attrs.rs` sit at the 400-line ceiling; relationship checks run in
  `parse_input` after all `output(...)` groups are collected.
- D10. The `exit_codes` coverage rule is split across `exit_codes/mod.rs`
  (rule, shared taxonomy defects, messages), `exit_codes/record.rs` (typed
  `DiagnosticRecord`/`FailureRecord` values) and
  `exit_codes/json_diagnostics.rs` (observed rule), with the unit, shape,
  snapshot, property and BDD suites in separately registered modules, so every
  file stays below the 400-line ceiling. The JSON wire contract lives outside
  the policy layer in `cargo-orthohelp/src/diagnostic_records.rs` (D14). The
  observed rule reuses the coverage rule's private `taxonomy_defects` and
  `is_valid_class_name` helpers rather than restating the contradiction
  predicate. `exit_codes/mod.rs` rather than `exit_codes.rs` satisfies
  `clippy::self_named_module_files` once the directory exists.
- D11. In the scripted-child end-to-end test, the child is the checked-in
  Python fixture `cargo-orthohelp/tests/fixtures/exit_diagnostics_child.py`,
  invoked through `process_runner::run_with_policy` with closed stdin, a
  bounded deadline and capture limit, and the closed `CargoEnvironment`
  allow-list; the parent verifies empty stdout, exact record count and observed
  status before calling `check_json_diagnostics` with records translated by
  `cargo_orthohelp::diagnostic_records::parse_record`. The fixture stays
  packaged and contains no Cargo build.
- D12. Roadmap 7.2.5 closure is deferred until the merged implementation
  pass; the roadmap checkboxes were only set in the working tree as a reminder
  and must be revalidated against the final candidate before commit. Amended
  2027-01-01: the hosted CodeRabbit Developer Documentation pre-merge check
  requires a completed roadmap item to be ticked in the PR itself, so the three
  7.2.5 bullets and the parent task are ticked in this PR once their acceptance
  evidence exists (tracked code, tests and guides), with the merge and hosted
  CI evidence recorded beside the tick rather than gating it. The roadmap edit
  is validated by the same candidate-bound gates as the rest of the change, and
  the checkboxes are never ticked ahead of that evidence.
- D13. EP-M1, EP-M2 and EP-M3 are interleaved in one working tree and are
  validated as one candidate, so one gated milestone commit carries the
  completed 7.2.5 change. The commit omits `[skip ci]` because it completes the
  plan's implementation milestone.
- D14. Deviation from the approved interface sketch (2027-01-01). The hosted
  CodeRabbit `Domain Architecture` pre-merge check requires the policy layer
  not to depend on serialization formats, so `check_json_diagnostics` accepts
  typed `DiagnosticRecord` values (`Parsed(FailureRecord { class, code })` or
  `Malformed`, defined in `policy/rules/exit_codes/record.rs`) rather than
  `&[&[u8]]`. The JSON wire contract moves to the new adapter module
  `cargo-orthohelp/src/diagnostic_records.rs` (`parse_record`), which is the
  only code that reads the framed-record JSON and returns a per-record
  `Malformed` marker for the rule to map to `json_diagnostic_invalid`. The rule
  behaviour, report schema, finding codes and messages are unchanged; only the
  Rust signature and the internal parsing location differ. Unit, property, BDD
  and end-to-end callers now cross the adapter, and a new unit test drives the
  rule with typed records and no JSON fixture. Documented in ADR-0041, the
  users' guide, API guide, developers' guide, design docs and migration notes.
  Committed as `52e7c4292` after the full local gate sequence and pushed for
  hosted CI.
- D15. Assessment repair (2027-01-01). The ExecPlan completeness assessment
  raised two defects in the D14 adapter and rule, both repaired in the working
  tree without a plan deviation: (1) `parse_record` now validates the whole
  framed record as UTF-8 before JSON parsing, closing a gap where `serde_json`
  skips ignored members such as `message` without checking their UTF-8; the
  unit table and the BDD feature gained ignored and nested invalid UTF-8 cases.
  (2) The observed rule's messages no longer include the command path or the
  declared class name, both of which a hand-built `AgentCommand` can carry
  sensitive text in; the messages now name only the one-based index, the
  observed status and the expected class relation, and the snapshots reflect
  the shorter wording. A new `json_diagnostics_message_tests` module asserts
  sentinels in the path, declared class and record class never reach the
  serialized report. A follow-up review noted that `wrong_code_message` still
  echoed the record's reported code; that value is now removed too, and a test
  asserts the reported code never appears in the message. The `uncoveres`
  identifier in `exit_codes_proptests.rs` was renamed to `uncovers`.
- D16. Assessment repair (2027-01-02). The whole-plan assessment follow-up on
  `3c44cfb68` resolved the reported-code finding but raised one remaining
  in-scope safety issue: the static coverage rule's `exit_code_invalid` and
  `exit_code_missing` messages copied `command.path` verbatim, and a hand-built
  `AgentCommand` can carry a sensitive path there. The static rule now
  identifies a command occurrence by its one-based position in command-path
  order ("the command at position N in command-path order") and never echoes
  the path; occurrence ordering and the equal-path tie behaviour are unchanged.
  A new `exit_codes/message_tests` module places path sentinels in the command
  path for both finding categories, for equal-path siblings and for path-order
  ordinal checks, asserting the serialized report never contains them. The
  static rule still names a declared class after it matches the protocol
  grammar, which ADR-0041 explicitly permits; the ExecPlan's message contract
  was reconciled to distinguish the observed rule's stricter rule (no field
  text at all) from the static rule's grammar-gated class name, and ADR-0041,
  the users' guide, API guide and developers' guide were updated. Snapshots
  were refreshed.
- D17. Assessment repair (2027-01-02). The whole-plan assessment follow-up on
  `482742a27` accepted the D16 path repair but raised one remaining in-scope
  message-contract defect: `collect_dangling_target_defects` copied a
  grammar-valid but undeclared code target into `exit_code_invalid`, and
  `collect_mixed_role_defects` copied an undeclared target shared by code `0`
  and a positive code. ADR-0041 and the message contract permit static findings
  to name only a grammar-valid *declared* class. Both collectors now report an
  undeclared target generically ("code N targets an undeclared class", "a class
  is mapped by both success code 0 and a failure code"); a mixed-role class is
  still named when the command declares it and the name matches the grammar.
  `exit_codes/message_tests` gained serialized-report sentinel cases for a
  grammar-valid dangling target and for an undeclared mixed-role target, and
  the existing dangling-target assertions no longer expect the target name. The
  ExecPlan contract paragraph, ADR-0041 and the guides now say that undeclared
  targets are never echoed.

## Artefacts and notes

Planning used `execplans`, `codegraph-mcp`, `rust-router`, `rust-verification`,
`kani`, `verus` and `firecrawl-mcp`. All requested skills were available.
Loading verifier guidance ran no proofs. Use the same skills when revisiting
tool selection. Review evidence belongs with its milestone, including the
candidate SHA and actual exit statuses.

## Outcomes & retrospective

EP-M1, EP-M2 and EP-M3 are implemented and locally validated as one candidate
(decision D13): the derive attribute and both schema owners carry the keyed
taxonomy through shared raw-key validation, the bridge validates at its first
decode boundary, and the two opt-in policy rules report static coverage and
observed diagnostic evidence separately. Local deterministic gates are green
except that a single `make test` invocation did not return its own exit code
under host saturation; its coverage was assembled from the capped run plus
`make test-scripts`, the `ortho_config` trybuild pair and the workspace
doctests, all green. The `ortho_l10n` boundary binary has 67 of 72 non-ignored
contracts passed locally and five still queued at the cap. No proof is
introduced or materially changed. Roadmap 7.2.5 closure was taken in this PR
under the amended D12; the milestone CodeRabbit CLI review, hosted CI and merge
remain. Hosted CI on head `f20b0f03e` was green; the D14 adapter repair was
committed as `52e7c4292` after the full local gate sequence (`/tmp/r7cgate-*`)
and `141cb3e76` refreshed this plan. The ExecPlan completeness assessment on
`141cb3e76` raised two defects and one identifier typo; their repair passed the
full local gate sequence (`/tmp/r8gate-*`) and was committed as `d0392c159`. A
follow-up on `d0392c159` resolved both defects and closed the Testing item,
leaving only the `wrong_code_message` echo of the reported code, removed in
`b686f44a3` after the `/tmp/r9gate-*` sequence. The follow-up assessment on
`3c44cfb68` then found the static coverage rule still echoed `command.path`;
decision D16 replaces that echo with a one-based command position in
command-path order, committed as `44183e2ea` after the `/tmp/r10gate-*`
sequence. The follow-up assessment on `482742a27` then found that static
`exit_code_invalid` findings still echoed an undeclared code target (a dangling
target, and an undeclared class shared by code `0` and a positive code);
decision D17 reports those generically and keeps naming only declared,
grammar-valid classes. Hosted CI, the renewed whole-plan assessment, review
convergence and merge still follow.

## Revision note

2026-12-31. Initial draft incorporates the parent version decision and
independent reviews. Implementation remains subject to A1–A4 and explicit
approval.

2027-01-01. Records the approval baseline, implementation decisions D1–D13,
gate-repair and false-positive findings, and the frozen-candidate gate evidence.

2027-01-01. Review repair on the restacked head `f20b0f03e`: records the hosted
CodeRabbit pre-merge warnings and their dispositions — Developer Documentation
(Python 3 prerequisite documented, roadmap 7.2.5 ticked under amended D12,
ExecPlan progress refreshed), Domain Architecture (the JSON wire contract moves
from the rule into the `cargo_orthohelp::diagnostic_records` adapter and
`check_json_diagnostics` now accepts typed `DiagnosticRecord` values, decision
D14), and Testing (Overall) follow-ups (deterministic alias-acceptance unit
cases and the test-name typo fix).

2027-01-01. ExecPlan completeness assessment repair on `141cb3e76`: records the
two correctness and safety findings (invalid UTF-8 in ignored and nested record
fields; observed-diagnostic findings echoing the command path and declared
class) and the remaining identifier typo, and the changes that answer them.

2027-01-02. Follow-up on the assessment reply for `d0392c159`: records that the
reported code is no longer echoed by `wrong_code_message`, the new
`wrong_code_finding_never_echoes_the_reported_code` test, the `/tmp/r9gate-*`
gate evidence and commit `b686f44a3`.

2027-01-02. Follow-up assessment repair on `3c44cfb68`: decision D16 replaces
the static coverage rule's command-path echo with a one-based command position
in command-path order, adds `exit_codes/message_tests` path-sentinel coverage,
and reconciles the static versus observed message contract in the plan,
ADR-0041 and the guides. The `/tmp/r10gate-*` sequence passed and the repair is
committed as `44183e2ea`.

2027-01-02. Follow-up assessment repair on `482742a27`: decision D17 removes
the undeclared code-target echo from the static coverage rule's dangling-target
and mixed-role defects, adds serialized-report sentinel tests for both paths,
and records in the plan, ADR-0041 and the guides that only declared,
grammar-valid class names are echoed.
