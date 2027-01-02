# Model application-level execution ledgers (9.3.1)

Status: DRAFT (awaiting explicit owner approval)

Branch: `9-3-1-execution-ledger-model`

Roadmap item: [9.3.1](../roadmap.md) in phase 9, execution ledger contracts.

## Purpose / big picture

A client submitting a build needs to know whether it can wait for completion
without writing a polling loop. Today a generated command can advertise
`mutation_effect = "submit"` while its `async_submission` is null. After this
work a client can discover a bare `--wait` switch, the field containing the job
identifier, paths to status commands, durable ledger support and whether a
retry can recover an in-flight job. A ledger is the application's durable
record of submitted work. A status lookup by itself still leaves the client
polling.

For example, `build submit` may return `job_id`, expose `build status` and
record jobs durably. Without a declared, usable `build submit --wait`, the
enabled behaviour checker should flag that command exactly once for missing
wait support. Adding the switch and declaring its purpose clears that finding.

## Constraints

Only this plan changes during drafting. Keep 9.3.1 open. Approval must precede
implementation. Preserve synchronous `OrthoConfig::load`, configuration source
precedence, prompts, existing diagnostics, locale negotiation, command parsing,
output destinations and exit codes. Generate no application flags or commands.
Never submit, poll, retry, persist, inspect job responses or log job data.

Leave configurable nouns, record schemas, timestamps, hashes, log and result
references, listing and pruning to 9.3.2. Leave the local JSON Lines helper
decision to 9.3.3. Preserve the existing optional noun. Exclude retry matching,
idempotency keys and safety guarantees (7.2.8), new stream rules (7.2.4), the
check and generation command split (7.2.9) and asynchronous loading.

## Context and orientation

At `7a832d246574dd2c4bf263babcd4a3ca005cf751` on `main`, all three parts of 6.2
and step 7.2.1 are checked. Reuse their versioned generator and behaviour
policy. Steps 7.2.2 and 7.2.3 are also complete. The open 7.2.9 text still
speaks of meeting 7.2.3 in future. Use the existing library boundary now.
Before execution recheck the roadmap and symbols against the landing base. If
another change delivered a slice, verify its evidence and remove duplicate
work. If full checking has landed, exercise its existing composition too.

The derive parser in `ortho_config_macros/src/derive/parse/behaviour_attrs.rs`
feeds `generate/docs/behaviour.rs` under that derive directory. Its
`build_behaviour_metadata` produces the documentation intermediate
representation (IR) in `ortho_config/src/docs/ir/behaviour.rs`. In
`cargo-orthohelp/src/agent_context/mod.rs`, `bridge_ir_to_agent_context`
projects redacted metadata, then `walk` maps `MutationKind::Submit` but sets
`async_submission` to `None`. `ortho_config/src/agent_context/mod.rs` already
defines `AsyncSubmission`, its `Inline` and `Submit` modes, and
`SupportDeclaration`. The root lacks the ledger field marked planned in design
§8.1.

The survey found direct literals in generation, policy fixtures, schema round
trips and consumer tests. The historical `ortho-agent-cli-roadmap` plan used 12
files and 1,500 net lines for a documentation overhaul. The issue 444 Boolean
plan guarded absence and snapshot review. Neither provides a comparable series
of implementation budget increases.

## Conformance basis

Use the following repository documents at the baseline above. No separate terms
of reference are required by the roadmap.

- [Agent-native CLI design](../agent-native-cli-design.md) §§3.2, 6.6 and 8
  govern the declaration, consumer defaults and lint. Follow
  [ADR-0003](../adrs/adr-0003-define-schema-ownership-for-agent-native-contracts.md)
  for independent schema ownership and
  [ADR-0008](../adrs/adr-0008-agent-native-policy-configuration.md) for mode.
- [Generator design](../cargo-orthohelp-design.md) §6.3.1 and
  [crate design](../design.md) locate the bridge and facade.
  [Clap dispatch](../clap-dispatch-and-ortho-config-integration.md) and
  [CLI localization](../cli-localization-design.md) bound command paths,
  localized summaries and stable identifiers.
- Use [injected dependencies][injection] and [fixture guidance][fixtures]
  for isolated tests. Follow [doctest guidance][examples] for executable
  examples and [complexity guidance][complexity] for small modules.
- Use `execplans` to maintain this record, `codegraph-mcp` for exploration,
  `rust-router` and `rust-verification` to select tests, and `kani` and `verus`
  to reconsider proof scope if semantics change. Use `firecrawl-mcp` for
  external gaps. The
  [GitHub CLI watch example](https://cli.github.com/manual/gh_run_watch)
  illustrates a tool owning the polling loop. No watch protocol is adopted.

## Verification plan

### Abstract model

Consider a finite command tree with unique, case-sensitive paths made of
segments. Each command has a mutation, optional submission mode and optional
claims. Root durability is independent of every command. Missing evidence
grants no capability. An explicit false remains distinguishable from silence.

A submit candidate has either a submit mutation or submit mode. A disagreement
means a submit mutation with inline mode, or submit mode with a known
read-only, write or delete mutation. An unknown mutation leaves a submit mode
eligible. A usable wait requires consistent submit mode, a positive application
declaration and one unambiguous visible local Boolean option named `wait` that
accepts bare invocation. A parent flag, short spelling, positional argument,
required value or similarly named option cannot establish this. Optional
Boolean values count when bare invocation means true.

### Invariants and provisional lemmas

For each candidate in an enabled policy, the new finding count is one if usable
wait evidence is missing or contradictory, otherwise zero. Other commands and
disabled policy contribute zero. Existing findings survive. A submit with
undeclared mode therefore receives a finding. The rule reports missing
evidence, without asserting what an unobserved application does.

Check the following consequences against independent examples before coding.

- Holding wait evidence fixed, changing job identifiers, status targets,
  retry claims, language or ledger support cannot change the polling finding. A
  durable status-only workflow is the counterexample to accepting either.
- Adding the sole valid local switch to a consistent positive declaration
  removes exactly its own finding. Duplicating the switch destroys uniqueness.
- Permuting distinct paths preserves ordered results after path sorting.
  Count and severity follow from the disjoint per-command cases. Changing warn
  to deny preserves paths and codes. Off returns before evaluation.
- Projecting a legacy tree adds no positive assertion. Round trips preserve
  path segments, declaration presence and explicit false. A redacted input
  cannot establish wait support.

### Axioms and methods per obligation

Application authors own the truth of response, retry and durability claims. The
bridge can check the declared surface, never the application's execution.
External contexts are declarations too. Trust the existing redaction,
serialization and path construction boundaries and exercise them in tests.

Use exhaustive `rstest` rows over the finite decision classes and `proptest`
for trees, wire round trips and permutations. Check public adapters and real
processes separately. These are test obligations, not proved theorems. No new
unbounded algorithm, transition system or unsafe arithmetic warrants Verus or
Kani. There is no proof milestone or host-only verifier command. If scope grows
to a reusable state machine, stop for a revised model and approval. Require a
production-linked proof and exact pinned command then, without assumptions,
admissions or trusted bodies to bypass verification.

## Interfaces and dependencies

Use the same documentation attribute parser as existing behaviour metadata. The
proposed declaration inside the existing documentation attribute is
`behaviour(mutation = "submit", execution(...))`. The optional execution
members are `wait = true`, `job_id_field = "job_id"`,
`status_command = "build status"` (repeatable for distinct paths) and
`retry_recovery = false`. Use a separate root documentation attribute member
`execution_ledger = true`. A root need not submit work. Omission of the
execution block keeps legacy submit metadata intact.

Represent the block as an optional typed member of `BehaviourMetadata`. Use
optional Booleans for claims and a single non-blank, unpadded response key per
submission. Treat it as a literal top-level key. Represent status paths as
ordered arrays of segments in `status_commands`. Split canonical
single-space-separated paths in the same form as emitted command paths. Reject
empty segments, repeated paths and surrounding whitespace. Resolve each path to
exactly one different visible command in the projected tree. No shell
evaluation, alias guessing or invocation templates are involved.

Carry the optional root declaration through `DocMetadata` to
`AgentContext.execution_ledger: Option<SupportDeclaration>`. Omit absence, read
it as unsupported under §8.1 and preserve explicit `{"supported":false}`. Do
not mutate old documents to materialize defaults. Reject nested ledger
declarations at tree assembly, where placement first becomes knowable.

Extend the existing `AsyncSubmission` with the optional claims and paths. Emit
mode `Submit` only for an explicitly declared execution block on a submit
mutation. Preserve the declared `wait` value. Add an optional `wait_flag`
containing exactly `"--wait"` only when the positive declaration and projected
IR establish bare use. This distinguishes an invalid positive claim from a
working switch without changing every `AgentInput`. Derive evidence from the
same fields as `input::build_input`, including `CliMetadata.takes_value` and
`value_optional`. The policy also checks the unique matching local input's long
spelling, Boolean type and non-positional shape. A placeholder alone cannot
determine whether a value is mandatory.

Keep IR 2.0 and agent context 1 subject to compatibility tests. Default and
omit new absent members and empty path lists, preserve existing explicit nulls
for absent submission and noun, and keep wire enum spellings. Read missing or
null optional scalar claims as unknown. Reject wrong JSON types. Existing
readers must ignore added keys. Adding public Rust fields can break exhaustive
literals and patterns. Approval must explicitly accept this source migration.
Update callers together, initialize new optional fields to `None`, lists to
empty and use `..` in patterns. Keep facade paths and features intact.

Use existing dependencies first. Only test dependencies `googletest` and
`pretty_assertions` are newly authorized if absent. Use workspace caret
requirements and test-only imports. No new runtime dependency or crate.

## Plan of work and milestone acceptance

Each milestone starts with a failing behaviour test, verifies the intended
failure, implements the minimum change and refactors under green tests. Run the
focused commands below from the workspace root and the common gates at every
milestone. Require named tests to execute and pass. A zero-test filter,
unrelated build failure or unreviewed snapshot is insufficient.

### EP-M1. Declare and transport the contract

First freeze old JSON and downstream literal examples. Extend `BehaviourAttrs`,
`parse_behaviour_meta`, validation and token generation, then the IR, facade
exports and compact types. Preserve crate aliases. Reject execution on missing
or non-submit mutations, empty blocks, duplicate scalar declarations, malformed
paths, blank keys and non-Boolean claims. Allow partial declarations and
explicit false. Test parsing separately from generated public metadata. Add a
pass fixture `tests/trybuild/execution.rs` and focused
`tests/ui/execution_*.rs` cases under `ortho_config`, registered through
`tests/compile_fail.rs`. Review diagnostic spans and messages.

Extend `ortho_config/tests/docs_ir_behaviour.rs`, the agent-context
`tests_round_trip.rs` strategies and wire tests. Compare old bytes, old reader
projections of new payloads, malformed input errors, unknown fields, explicit
false and populated paths. Use `googletest` matchers in `rstest` cases and
`pretty_assertions` for structured differences.

```bash
cargo test --locked --offline -p ortho_config_macros --all-features --lib behaviour
cargo test --locked --offline -p ortho_config --all-features --test docs_ir_behaviour
cargo test --locked --offline -p ortho_config --all-features --lib agent_context
```

Require the warmed `make test` log to show both trybuild groups passing. An
implementation collapsing false into absence must fail this milestone.

### EP-M2. Generate usable evidence and lint submissions

Extend the fallible bridge on its redacted view. Validate root placement and
status references with path-specific errors before output. Traverse once for
command evidence and resolve references against the finished tree. Keep missing
or unusable wait inputs reportable, including hidden switches. Do not turn
those into generation errors. Reuse the existing ordering, finding constructor
and report counts in
`cargo-orthohelp/src/policy/rules/behaviour.rs::check_behaviour`. Append one
rule after current checks per command. Propose the stable code
`async_wait_missing` with a path and actionable declaration or switch remedy.
Keep the configuration-only check independent. A library deny finding changes
no process exit code by itself.

Extend `policy/rules/proptests.rs` beyond fixed absent submission metadata.
Build an independent expected sequence from labelled fixture cases. Compare
paths in diagnostics, code, severity, multiplicity and counts without sorting
actual results. Include old bypass and unknown-mutation findings, both
disagreements, legacy submits, inline work, name-only guesses, duplicate flags,
arbitrary permutations and empty trees. Snapshot mixed reports with `insta`
alongside semantic assertions. A status-only exemption or a global search
across sibling flags must fail.

```bash
cargo test --locked --offline -p cargo-orthohelp --all-features --lib agent_context
cargo test --locked --offline -p cargo-orthohelp --all-features --lib policy::rules
```

Expect valid bare and optional-value flags to clear only the new finding.
Unresolved, ambiguous or self-referencing status paths and a nested ledger must
fail projection clearly. Check off, warn and deny on the same fixtures.

### EP-M3. Demonstrate the caller workflow and document migration

Use the existing nested fixture pattern in
`cargo-orthohelp/tests/agent_context_contract.rs` and the real process setup in
`tests/global_option_policy_e2e.rs` in that crate. Add a non-submitting root,
one status command and two submits differing in bare wait support. Run the
binary with `--format agent-context` and `--format all`. Check the former emits
exactly the compact file plus a newline on stdout, the latter writes equivalent
`agent-context.json`, and diagnostics stay on stderr. Deserialize the artefact
into the public checker. Expect precisely the status-only submit to gain the
new finding. Verify a malformed reference fails without publishing a successful
context in a fresh output directory.

Name the process case `execution_ledger_generation`. Add `rstest-bdd` scenarios
for the two submits, disabled policy, missing ledger, explicit refusal and
legacy submit in the existing behaviour suite. Vary locale and summary fallback
while keeping identifiers and findings fixed. Pair focused `insta` snapshots of
IR JSON, compact JSON and policy JSON with semantic comparisons. Keep existing
human renderings stable. Use injected `EnvSource` and `MapEnv` or child-only
environment settings. Exercise existing precedence, localized diagnostics and
CLI regression suites unchanged. Never add in-process environment mutation.

```bash
cargo test --locked --offline -p ortho_config --all-features --doc
```

Require passing public examples, the BDD scenario “Status alone requires
polling” and the `execution_ledger_generation` process case in the common test
log. Reuse the bridge warm-up, cache serialization and offline fixtures.
Register any new nested build in warm-up with matching flags, features, target
and profile before timed tests. No online installs in tests.

Update design §§6.6 and 8, the generator design,
[users' guide](../users-guide.md), maintained translations,
[API guide](../cargo-orthohelp-api-guide.md) and
[developers' guide](../developers-guide.md). Document defaults, migration, the
new finding for legacy submits, limits of evidence, ownership and reuse of the
bridge and policy routines. Record substantive representation or policy
decisions in an ADR under the [style guide](../documentation-style-guide.md)
and link it from the design. Keep completed plans historical. Only after
accepted evidence, mark 9.3.1 and its delivered children complete, rerun
affected gates and reconcile this record with the final design.

## Concrete steps and common gates

Run the following sequentially in Bash. Prepare dependencies after manifest
changes with `cargo fetch --locked` once the lockfile is current. Use the same
logging pattern for focused commands, with a unique action per command. Use the
shared Cargo cache and managed compiler admission.

```bash
set -euo pipefail
suffix="$(get-project)-$(git branch --show-current | tr / -)"
for action in fmt check-fmt lint test markdownlint nixie; do
    make "$action" 2>&1 | tee "/tmp/$action-$suffix.out"
done
git diff --check
```

Expect zero exits, no unrelated formatting or generated drift and no new
warnings. `make fmt` formats Rust and Markdown. `make check-fmt` checks rustfmt
and pinned mdtablefix. `make lint` covers rustdoc, Clippy, Whitaker and Python
docstring coverage. `make test` includes nested warm-up, boundary preparation,
locked fetch, all-target all-feature Rust tests and pytest. It excludes
doctests. `make markdownlint` includes spelling and `make nixie` checks
Mermaid. The plan-only change uses fmt, check-fmt, markdownlint and nixie in
order. No owner-only host run is expected.

## Tolerances (exception triggers)

Proposed implementation ceilings from the survey are 1,800 net code lines
(1,500 for derive, bridge, policy, fixtures and tests plus 300 for literal
migration), 150 net configuration lines (100 for manifests and lockfile plus 50
for warm-up settings) and 600 net documentation lines (500 for guides, design,
ADR and translations plus 100 for migration examples). Stage the candidate and
use the recorded implementation start commit as `base`.

```bash
git diff --cached --numstat "$base" -- . ':(exclude)docs/execplans/**'
```

Count additions minus deletions independently. Count executable recipes, test
data, snapshots and generated fixtures as code, declarative files and lockfiles
as configuration, prose as documentation. Split mixed hunks by purpose. Exclude
only ExecPlans. Keep code files within 400 lines. Stop before exceeding a
ceiling, widening dependencies or changing a version, ownership or public
contract beyond this proposal. Record options and impact in the decision log,
mark blocked and await the owner's explicit decision.

## Risks

The main risks are source breakage for struct literals, false positives for
optional-value flags and new deny findings for legacy submissions. Freeze
legacy fixtures first and publish migration examples before enabling the
change. Review deny-mode reports on the nested fixture before release.

## Idempotence and recovery

Gate and push coherent milestone commits. Record candidate revision, commands,
exit codes, named test counts, reviewed diffs and log locations in the PR.
Preserve failing logs and minimized property cases. Correct the cause and rerun
in order. Never accept snapshots wholesale. Revert dependent commits in reverse
order if necessary, restoring consumers and producers together. No application
data needs migration. After publication retain read support for emitted fields
pending a compatibility decision. Never rewrite shared history.

## Progress

- [x] 2027-01-01. Confirmed prerequisites, traced declarations and reviewed
  schema and policy proposals with independent reviewers.
- [ ] Obtain explicit owner approval including Rust migration and lint impact.
- [ ] Complete EP-M1, EP-M2 and EP-M3 with evidence recorded separately.

## Surprises & discoveries

The compact input loses the distinction between optional and mandatory values.
Rejecting every value placeholder would reject valid Boolean flags. The IR
retains that distinction. Root support can exist without root mutation.

## Decision log

On 2027-01-01, schema review separated root durability from per-command
recovery. Policy review led to checking both disagreement directions and using
the projected IR for bare invocation. The proposed lint checks waiting only. A
missing identifier or status path alone does not force polling when waiting
works.

## Outcomes & retrospective

Planning only. The owner must explicitly approve this plan, including the
public Rust field additions and enabled-policy change, before implementation.
No roadmap completion, runtime evidence or proof result is claimed.

## Revision note

The first draft incorporates the schema and policy reviews. The remaining work
begins with approval and legacy compatibility fixtures.

[injection]: ../reliable-testing-in-rust-via-dependency-injection.md
[fixtures]: ../rust-testing-with-rstest-fixtures.md
[examples]: ../rust-doctest-dry-guide.md
[complexity]: ../complexity-antipatterns-and-refactoring-strategies.md
