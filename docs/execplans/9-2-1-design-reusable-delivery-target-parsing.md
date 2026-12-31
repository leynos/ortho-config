# Design reusable delivery target parsing (9.2.1)

Status: DRAFT (awaiting explicit owner approval).

Branch: `9-2-1-design-reusable-delivery-target-parsing`.

Roadmap item: [9.2.1](../roadmap.md#92-delivery-and-feedback-contracts).

## Purpose / big picture

A downstream command needs to route one generated artefact. Today it can
describe delivery support but has to interpret `--deliver` itself. With the
proposed opt-in parser, `--deliver file:reports/a:b` selects the complete path
`reports/a:b`. A misspelt scheme produces a structured refusal listing every
valid form before any output is opened. The application still decides what
bytes to send and where it has permission to send them.

This pull request contains only this living execution plan. The roadmap says
“Design”. The proposed acceptance bar includes a working reusable parser and a
downstream conformance example to demonstrate the design. The owner must
explicitly choose that scope before work starts. A design-only decision calls
for a revised plan and leaves shipping and consumer migration pending.

## Constraints

Keep the roadmap untouched during planning. Exclude production transports, a
generic sink trait, payload schemas, feedback storage (9.2.2), profile storage
(9.1.3), ledgers, retries, authentication, and changes to downstream
repositories. Add no automatic flag, loader, macro, generator, or schema
behaviour. Preserve default features, supported platforms, minimum Rust
version, CLI spellings, exit codes, diagnostics and locale negotiation.
Preserve defaults < file < environment < explicit CLI precedence, including the
handling of absent flags. No new configuration source is implied.

Follow `AGENTS.md`, keep code files within 400 lines, use capability-based file
access and inject the environment. Keep historical plans and accepted
architecture decision records (ADRs) intact. Never expose a raw target,
credential, path, response body, or payload in diagnostics or telemetry.

## Context and orientation

At `7a832d246` on `main`,
[step 6.2](../roadmap.md#62-add-compact-agent-context-output) is complete.
Reuse its generator, version checks and downstream `context --json` convention.
The open 9.2.1 has no profile-store prerequisite. The checked 9.1.2 and its
historical verification notes confer no new work.

CodeGraph located `DeliveryRoute { supported, target }` in
`ortho_config/src/agent_context/mod.rs` and round trips in
`tests_round_trip.rs`. The optional target is a descriptive string, even
`remote`. Absent `delivery_route` defaults to `null`. Neither advertises a
destination by inference. The “when declared” list in
[the generator design](../cargo-orthohelp-design.md) describes metadata.
[The system design](../design.md) still defers parser contracts. CodeGraph
found no equivalent runtime parser. Leave the v1 wire shape unchanged.

`write_atomic_json` in `cargo-orthohelp/src/output/mod.rs` prepares a
directory, writes and syncs temporary content, replaces, then syncs the parent.
Its static filename, JSON logging and tool errors constrain reuse. The macro's
`atomic_write` in
`ortho_config_macros/src/derive/generate/localization/artefact/mod.rs` is
build-time code. Reuse the publication sequence where suitable without making
the facade depend on either tool. Recheck for new helpers before extracting
anything. Existing facade test dependencies cover the proposed assertions,
temporary directories, snapshots and generated cases. Neither manifest declares
`url` and the base lockfile has no such package.

The [6.2.3 plan](6-2-3-define-downstream-context-json-command-naming.md)
estimated about 400 net code lines excluding snapshots. It covered a narrower
naming contract. The [9.1.2 record](9-1-2-profile-redaction-metadata.md) shows
module splitting and cold-build pressure. Neither provides a comparable series
of repeated size increases for a parser with two effect boundaries.

## Conformance basis

Trace requirements to [agent-native CLI design](../agent-native-cli-design.md)
§2.2, §6.3, §6.8 and the legacy defaults table, and to
[ADR 0003](../adrs/adr-0003-define-schema-ownership-for-agent-native-contracts.md)
for schema ownership. Delivery is a soft dependency. Weaver may retain its
temporary three-form adapter until §9.2 ships, then replace it within the next
consumer release with the OrthoConfig shape prevailing on conflict. Plan
approval alone starts no migration clock.

Consult [clap dispatch](../clap-dispatch-and-ortho-config-integration.md) for
the application boundary and [CLI localization](../cli-localization-design.md)
for locale selection and fallback. Follow the
[style guide](../documentation-style-guide.md) for decisions and examples.

- Isolate effects with
  [injection](../reliable-testing-in-rust-via-dependency-injection.md).
- Share setup using [fixtures](../rust-testing-with-rstest-fixtures.md).
- Keep examples small using [doctest guidance](../rust-doctest-dry-guide.md).
- Separate parsing, rendering and effects following the
  [complexity guide](../complexity-antipatterns-and-refactoring-strategies.md).

Use `execplans` to maintain this record and `codegraph-mcp` for exploration. The
`rust-router`, `rust-state-machines`, `rust-verification`, `kani` and `verus`
skills informed selection. Both prover skills were available. Use
`firecrawl-mcp` for external gaps. Relevant references are
[URL parsing](https://docs.rs/url/latest/url/struct.Url.html#method.parse) and
[HTTP semantics §9.2.2](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2)
on replaying non-idempotent requests.

## Verification plan

### Independent model and obligations

Let the domain be all finite UTF-8 strings. The proposed language is the
disjoint union below. The destination is data and grants no authority.

- `stdout` alone denotes the standard output stream.
- `file:` followed by a non-empty path without NUL denotes those exact
  remaining bytes. Preserve whitespace, Unicode, drive letters and colons. No
  expansion, canonicalization, existence check or directory creation.
- `webhook:` followed by an absolute `http://` or `https://` URL denotes
  the original suffix. Require those literal lowercase prefixes, a non-empty
  authority and a parsed host. Reject raw whitespace, controls, backslashes,
  user information (including an empty user before `@`), fragments including an
  empty `#`, and invalid ports. Permit IPv6 literals, ports and queries. Check
  lexical exclusions before URL normalization. Delegate remaining syntax to the
  approved URL parser. Network policy belongs to the caller.

No trimming or case folding. Everything else fails. Distinguish unsupported
scheme, malformed form (including missing payload or extra stdout data),
invalid path and invalid URL. Every refusal exposes the same ordered choices
`stdout`, `file:<path>`, `webhook:<url>`. Only the reason and choices are
needed to render an error. Choose the unknown-scheme reason for empty input.

The following are provisional arguments to challenge before coding.

1. Distinct initial tokens and the absence of a suffix on stdout make
   competing successes impossible. For each admitted form the first colon fixes
   the suffix uniquely. Rejoining a successful kind and its original data must
   recover the input, even when a URL library normalizes its view. Conversely
   each admitted input must yield that kind. This rules out storing only a
   normalized URL or splitting on every colon.
2. The complement yields a refusal without effects. A common ordered choice
   set must survive all error paths and locale changes. Safe parser formatting
   alone cannot establish that the CLI hides the argument.
3. Given exclusive fixture ownership, a complete staged file and a filesystem
   supporting atomic same-directory replacement, the old entry (or absence) is
   observable up to replacement and the complete new entry afterwards. A
   pre-commit failure preserves the old state. A later sync failure cannot
   imply rollback. Crash durability and concurrent writers are separate.
4. For one attempt, a received final response implies its exact status remains
   visible even on failure. No response implies no status. Retryability is a
   separate caller judgement. Neither result authorizes automatic replay.

M1 checks 1–2 through finite tables and differential properties. M2 checks 2–4
through a real caller. Sampled properties cannot prove all strings. The
remaining assumptions are the URL library's syntax, operating-system
replacement guarantees, and the fixture's HTTP peer and clock. No claim extends
to arbitrary filesystems, live services or other callers.

No formal milestone is warranted. Literal dispatch and borrowed string
operations need no custom unbounded algorithm. A bounded Kani alphabet would
omit important URL and Unicode cases. Verus cannot establish external parser,
filesystem or network behaviour from a model of routing alone. Reassess before
adding a custom scanner or stateful policy. If unbounded logic becomes
necessary, first revise the plan with production refinement, a pinned Verus
command and non-vacuous acceptance evidence. Defer solver details. Never bridge
a gap with assumptions, admissions or trusted bodies.

## Interfaces and dependencies

Propose a default-off `delivery` feature in `ortho_config/Cargo.toml` with
optional `url = "2"` using the smallest compatible feature set. Check the
resolved graph and minimum supported Rust version before adoption. Keep
third-party types private. Expose `ortho_config::delivery::DeliveryTarget` with
`FromStr`, private validated storage and a read-only kind and suffix view. Use
`camino` at the path boundary. A typed `DeliveryTargetError` exposes a stable
reason and static ordered forms. Redact target `Debug`, omit raw-value
`Display` and avoid error sources that reproduce input. Do not add an
`OrthoError` variant or implicit serialization. In particular, a metadata name
must never cause a network request.

## Plan of work

Proceed only after the owner states “Approve 9.2.1 including the opt-in parser,
URL policy and dependency, and downstream conformance example.” Record the
decision and baseline commit in this plan. No human-only shell command, live
webhook, credential or release is required. If the owner chooses design alone,
stop and revise the deliverable before implementation.

Use the two milestones below as independently gated rollback points. For each,
run applicable existing regression checks first. Add failing tests before
production changes, capture the intended failure, implement the minimum change,
refactor and rerun. A missing symbol only establishes an absent API. Confirm
semantic sensitivity with the named wrong behaviours in a disposable working
diff, then remove only those deliberate changes.

### M1. Establish the parser and refusal contract

Record the accepted grammar, error and feature boundary in a new ADR using the
next free number under `docs/adrs/`. Link it from
`docs/agent-native-cli-design.md` §6.8 and `docs/design.md`. Distinguish the
parser from deferred feedback in both and in `docs/cargo-orthohelp-design.md`.
Describe the private representation, reasons for retaining original bytes,
reuse by application entry points and the unchanged schema. Add a compiling
opt-in example and migration notes to `docs/users-guide.md` and maintained
translations. Update `docs/developers-guide.md` and `docs/contents.md`. Keep
the end-to-end conformance claim pending M2.

Implement in `ortho_config/src/delivery/` with a gated module declaration in
`ortho_config/src/lib.rs`. In module `rstest` tables and proposed
`ortho_config/tests/delivery_target.rs`, exercise all forms, `file:C:\a:b`,
`file: résumé`, `webhook:https://[::1]:8443/a:b?q=x:y`, empty input, `STDOUT`,
`stdout:`, `file`, `file:`, embedded NUL, `webhook:`,
`webhook:https:example.org`, missing host, invalid port, user information,
fragments, controls, backslashes, wrong protocol and `ftp:secret-sentinel`.
Match kinds and typed reasons with `googletest` and compare exact ordered forms
and suffixes with `pretty_assertions` and diagnostic messages.

Generate arbitrary strings, tagged non-empty NUL-free paths, constructed valid
URLs with embedded delimiters and malformed prefixes with `proptest`. Use
independently labelled generators and a prefix-removal oracle. For arbitrary
successes reconstruct the original, for failures check all forms and sanitized
rendering. Include positive witnesses so rejecting everything fails. Retain
minimized regressions. Confirm truncating a suffix and omitting one choice both
fail. No file or client should be needed to parse.

Run from the root with the shared Cargo cache. The test names below are
proposed additions unless identified as existing checks.

```bash
cargo check -p ortho_config --no-default-features
cargo check -p ortho_config --no-default-features --features delivery
cargo tree -p ortho_config -e normal
cargo test -p ortho_config --features delivery --lib delivery
cargo test -p ortho_config --features delivery --test delivery_target
cargo test -p ortho_config --features delivery --doc
make msrv-build
```

Require both feature configurations to compile, the default normal graph to
exclude the new dependency, named cases and doctest to execute and pass, and a
successful minimum-version build. The minimum-version target builds all
workspace targets and features. Run the common gates below.

### M2. Demonstrate the application boundary and close 9.2.1

Add a feature-gated example `ortho_config/examples/delivery_target.rs` and
integration targets `delivery_behaviour` and `delivery_e2e` under
`ortho_config/tests/`. Share fixtures via `rstest`. Bind `rstest-bdd` scenarios
from `tests/features/delivery.feature` within that crate. Run the built example
as a child with isolated environment and captured streams. Resolve its path
from Cargo build output, outside timed tests. Never start a nested build in a
test. Keep example adapters private, limited to fixture capabilities and opaque
fixed bytes.

- Check explicit stdout produces exactly the artefact, and invalid input
  exits unsuccessfully with no artefact, file mutation or peer request.
  Exercise a sentinel in rejected and accepted URLs. Parse after argument
  capture to avoid clap echoing invalid values. Compare structured reasons
  separately from human stderr and machine diagnostics using focused `insta`
  snapshots with semantic assertions. Check for leakage before normalization.
  Exercise `en-US`, `fr` and unsupported-locale fallback with fixed fixture
  messages. Keep scheme spellings invariant.
- In an isolated `cap_std` directory, test create and replacement. Stage
  exclusively beside the target, write fully, flush, sync, close and atomically
  replace. Never truncate in place or remove the old file first. Pause at a
  barrier before replacement, read old bytes, release, then read full new
  bytes. Inject partial writes, sync and rename failures. Assert unchanged old
  bytes or continued absence, cleanup of owned temporary files and surfaced
  cleanup errors. Report post-replacement parent-sync failure as published with
  uncertain durability where supported. Fail closed on unsupported replacement.
  A direct overwrite must fail the test.
- Use an ephemeral loopback peer only. Restrict the example to the injected
  endpoint, disable redirects and retries, and check one request containing the
  exact opaque bytes. For 204, 307, 400, 429 and 503 show the numeric status
  and an injected retryable flag on the diagnostic channel, with success only
  for 2xx. Give 429 and 503 a positive fixture hint and vary one response's
  hint independently. Disconnect before headers and expire the deadline to
  require a visible transport failure with absent status. Reject a dropped
  non-success status or any second request. Bound headers to 8 KiB and fixture
  bodies to 1 KiB. Use a five-second overall deadline including shutdown,
  interrupt blocked reads and join the peer on all paths. These observations
  certify only the example. Applications own payloads, authorization, service
  policy, retry decisions and transport selection.

Exercise the derive and facade separately from rendered formats. Existing
`injected_env_loaders` and `cli_default_as_absent` check configuration paths.
Add a consumer regression using `MapEnv` and distinct default, file,
environment and explicit CLI values, removing the winner in turn and parsing
only the selected string. An invalid winner must refuse without fallback. Keep
sentinel secrets out of configuration diagnostics. Existing locale suites guard
negotiation. Round-trip absent and legacy `remote` metadata and compare
generator output to existing golden expectations. Do not refresh unrelated
snapshots.

```bash
set -euo pipefail
bin_path=$(mktemp)
trap 'rm -f "$bin_path"' EXIT
cargo build -p ortho_config --features delivery --example delivery_target --message-format=json |
    tee /tmp/delivery-example-$(get-project)-$(git branch --show-current | tr / -).out |
    jq -er 'select(.target.name == "delivery_target" and .executable != null) | .executable' > "$bin_path"
DELIVERY_EXAMPLE=$(cat "$bin_path")
export DELIVERY_EXAMPLE
test -x "$DELIVERY_EXAMPLE"
cargo test -p ortho_config --features delivery --test delivery_behaviour --test delivery_e2e
cargo test -p ortho_config --all-features --test injected_env_loaders --test cli_default_as_absent
cargo test -p ortho_config --all-features --test locale_resolver --test localized_parse
cargo test -p ortho_config --all-features --lib agent_context
cargo test -p cargo-orthohelp --all-features --test agent_context_contract
```

Wire example preparation and the injected executable path into Make warm-up so
a clean `make test` also locates the matching binary with the correct flags.
Require executed scenarios, unchanged existing outputs and the common gates.
Update guides with conformance limits. Only after all evidence passes may the
implementer check 9.2.1 and its four children, record outcomes, and repeat
documentation gates on the final diff. Leave 9.2.2 open.

## Concrete steps and validation

For this plan alone run `make fmt`, `make check-fmt`, `make markdownlint`,
`make nixie` and `git diff --cached --check`. Inspect the staged plan and
confirm it is the only changed path. For both implementation milestones run the
focused commands above and all common gates sequentially through `scrutineer`.
Use Bash with the same logging pattern for focused commands, giving each
invocation a distinct action.

```bash
set -euo pipefail
suffix="$(get-project)-$(git branch --show-current | tr / -)"
for action in fmt check-fmt markdownlint nixie lint test; do
    make "$action" 2>&1 | tee "/tmp/$action-$suffix.out"
done
git diff --cached --check
```

`make fmt` applies Rust and Markdown fixes. `make check-fmt` checks Rust and
pinned mdtablefix. Markdown lint includes spelling and Nixie validates diagrams.
`make lint` covers rustdoc, Clippy, Whitaker and Python docstring coverage.
`make test` includes nested warm-up, boundary preparation, locked fetch,
all-target all-feature Rust tests and Python tests. Rust doctests need the
separate command above. Require exit zero, no new warnings and non-empty
relevant test runs. A timeout or queued build supplies no pass. Record
revision, platform, commands, exit codes, test counts, snapshot review and log
paths in the execution record. Keep host-specific filesystem evidence labelled
by platform. No external service or prover run is a gate.

## Tolerances (exception triggers)

Planning permits this file only. For implementation record `BASE` as the
approved starting commit. Stage all intended files, then use
`git diff --cached --numstat "$BASE" -- . ':(exclude)docs/execplans/**'`. Sum
additions minus deletions within each category independently, counting each
whole file once. Include generated files and count each path once. Proposed
ceilings include contingency.

- Code, including tests, examples, snapshots, features in Gherkin and Make
  recipes, has 1,600 net lines. Allow 400 for parsing and tables, 300 for
  properties and caller regressions, 700 for two effects and their fixtures and
  200 for integration and diagnostics.
- Configuration has 600 net lines for manifests and lockfile, allowing 50
  for feature and target wiring and 550 for URL dependencies and variance.
- Documentation under `docs/` outside plans has 550 net lines, including
  250 for the decision and design, 200 for guides and 100 for index,
  translations and roadmap evidence.

Stop before exceeding any ceiling or 32 non-plan files, adding another
dependency, changing a protected interface or extending the example into
production. After three unsuccessful fixes for one failure, pause for
diagnosis. Record the evidence, options and trade-offs in the decision log and
obtain owner direction before widening scope. No elapsed-time cutoff applies to
healthy build queues.

## Risks

URL normalization can silently change a signed destination. Keep the raw suffix
private and explicitly accessible to the authorized caller. A parsed URL alone
is insufficient authority. Library version drift can change acceptance, so
review lockfile changes and rerun boundary cases. Platform replacement
semantics may differ. Record unsupported cases explicitly and never substitute
a copy. Example logic can grow into a second transport library. Limit the peer
to deterministic local exchanges and escalate if that requires new production
machinery.

## Idempotence and recovery

Update this plan after each decision and milestone. Gate and push atomic
commits. Use the repository checkpoint convention between milestones. Review
`git diff --cached` and retain logs before retrying a corrected candidate. Keep
each run's files private to its temporary directory. After a timeout, close
owned handles and clean only owned staging files. Do not replay an uncertain
webhook. Inspect a published file before any recovery. Revert published changes
with `git revert <commit>` newest first, including dependent examples,
documentation, lockfile and completion marks, then repeat affected gates. Never
rewrite shared history. Reverting this planning commit alone removes only the
plan.

## Progress

- [x] 2027-01-01 00:15 CET. Confirmed the branch base, open task, completed
  prerequisites, existing metadata and private writers with Wyvern support.
- [x] 2027-01-01 00:16 CET. Applied community review of the public interface,
  failure visibility and downstream evidence.
- [ ] Obtain explicit scope and plan approval from the owner.
- [ ] Complete M1 and attach parser and compatibility evidence.
- [ ] Complete M2, record caller evidence and close only the accepted item.

## Surprises & discoveries

The metadata example `remote` is broader than the input grammar. Parsing
metadata as a destination would break older callers. Also, the existing JSON
writer can fail after replacement, which requires separate published and
unpublished failure cases.

## Decision log

- 2027-01-01. Propose a separate opt-in parser to preserve existing consumers
  and constrain the URL dependency. Approval remains outstanding.
- 2027-01-01. Expert review added CLI echo checks, post-replacement failures
  and independent retryability evidence. These close gaps in parser-only tests
  without transferring application policy to the facade.

## Outcomes & retrospective

The planning deliverable defines the proposed contract, acceptance evidence and
recovery path. No runtime, proof, schema or roadmap change has occurred. Record
measured outcomes and remaining limitations here during execution.

## Revision note

The first draft incorporates the metadata and effects review. The next decision
is the owner's approval of executable scope.
