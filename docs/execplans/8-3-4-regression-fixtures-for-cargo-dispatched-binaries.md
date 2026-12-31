# 8.3.4 Add regression fixtures for Cargo-dispatched binaries

Status: DRAFT (awaiting explicit owner approval)

Branch: `8-3-4-regression-fixtures-for-cargo-dispatched-binaries`

Roadmap item: [8.3.4](../roadmap.md) in §8.3.

Keep this execution plan (ExecPlan) current through approval, implementation,
verification and recovery. The planning change ends with this document.

## Purpose / big picture

A developer can run `cargo-orthohelp --help` successfully even when
`cargo orthohelp --help` is broken. Cargo passes an extra word to the
executable. Give maintainers a reusable fixture that exercises both ways of
passing that word to the built binary. Demonstrate that losing support for it
makes both regressions fail while ordinary top-level help still works.

## Context and orientation

At `7a832d246574dd2c4bf263babcd4a3ca005cf751` on `origin/main`, 8.3.4 is open.
Its sole prerequisite, 8.3.1, shipped
`ortho_config::cargo::external_subcommand`. Items 8.3.2 and 8.3.3 are complete.
Read the older wrapper wording in light of the amendments below. Keep the
single-enum derive example and the targeted rejection of `cargo_subcommand` and
`cargo_bin`. Leave 8.3.5 deferred until a second tool constructs wrapper
`DocMetadata` by hand. Only `cargo-theorem` qualifies in the roadmap. Another
dispatch test supplies no such evidence.

In `cargo-orthohelp/tests/cli_dispatch.rs`, the existing
`help_output_matches_snapshots` table already covers top-level help, direct
injected help and real Cargo. It checks status and snapshots the usage lines.
`run_cargo_dispatch` embeds the name and prepends the binary directory to
inherited `PATH`. Its error cases also need to keep working. The gap is
reusable, isolated execution with an independent check of inner help.

Keep `ortho_config/tests/cargo_entry_point.rs` and
`ortho_config/src/cargo/tests.rs` responsible for the facade and parser.
`ortho_config/tests/documentation_examples/cargo_derive.rs` exercises the
derive example. Its sibling `cargo_runner.rs` constructs paths for generated
workspaces and builds. Importing that machinery would add build state to a
help-only test. Reuse the existing binary locator, deadline runner and usage
extractor instead.

The [8.3.3 plan][8] records about 120 of 150 planned production lines for
8.3.1, qualitative scope growth in 8.3.2 and a 650-line prototype reaching
1,045 lines in 8.3.3 as consumer reductions and table data accumulated. No
comparable repeated fixture budget increase was identified. Count test code and
avoid another prototype target.

## Conformance basis

Use the following documents at the baseline above. No separate terms of
reference govern this item.

- [Design §4.17](../design.md),
  [ADR-0004 and amendments][adr-0004] and [ADR-0038][adr-0038] define the entry
  point, usage forms and macro decision.
- [Agent-native CLI](../agent-native-cli-design.md),
  [cargo-orthohelp design](../cargo-orthohelp-design.md), [clap dispatch][clap]
  and [CLI localization](../cli-localization-design.md) govern caller-visible
  output and the separation between dispatch and configuration.
- Follow
  [dependency injection][reliable], [rstest fixtures][rust],
  [doctest reuse](../rust-doctest-dry-guide.md) and
  [complexity guidance][complexity] for isolated children, fallible setup and
  small helpers.
- Consult [contents](../contents.md), [layout](../repository-layout.md),
  [developer conventions](../developers-guide.md), the
  [style guide](../documentation-style-guide.md) and `AGENTS.md`. Use
  `execplans`, `codegraph-mcp`, `rust-router`, `rust-unit-testing` and
  `rust-verification`. The supplied `kani` and `verus` guidance informed
  selection. CodeGraph found the dispatch symbols. Its documentation index was
  empty, so known document paths were read directly under the skill's
  file-reading rule. Use `firecrawl-mcp` for external reference gaps.

## Constraints

Keep all runtime code, CLI syntax, exit codes, diagnostics, locale negotiation,
agent output and configuration semantics unchanged. Precedence stays defaults,
files, optional selected profile, environment, then explicit command-line
arguments. No migration, new trait, macro, telemetry, metadata helper, example
binary, build target, dependency or public API is required. Leave the existing
derive, facade, documentation and localization tests independent. Never install
a tool, compile a fixture, mutate the parent environment or change a snapshot
to make a dispatch test pass.

## Verification plan

### Abstract model and invariants

For an already built executable B named `cargo-N` with the platform suffix, an
independent command name N and a known inner usage U, observe normal exit code,
standard output and standard error. Assume an executable Cargo and an unaliased
external name. The three rows below specify arguments after the executable
name. Each row must pass independently.

| Route        | Executable | Arguments          | Required observation for orthohelp       |
| ------------ | ---------- | ------------------ | ---------------------------------------- |
| Flat control | B          | `--help`           | 0 and `Usage: cargo <COMMAND>`           |
| Injected     | B          | `orthohelp --help` | 0 and `Usage: cargo orthohelp [OPTIONS]` |
| Dispatched   | Cargo      | `orthohelp --help` | 0 and `Usage: cargo orthohelp [OPTIONS]` |

The [Cargo Book][custom] specifies injection and warns that Cargo can prefer
`$CARGO_HOME/bin`. Dispatch must find B through the controlled search path. A
missing executable must never fall back to an installation. The direct route
supplies N once. Cargo receives N as its command and supplies the token itself.
Compare each inner usage with U independently. Two empty outputs or two parent
help pages would pass equality alone. A signal, spawn error or timeout proves
no row.

### Methods and formal verification decision

Use finite `rstest` cases for command construction and the existing process
table for end-to-end behaviour. The behavioural scenario is a built tool
available only on the child's search path, invoked through Cargo, reporting
inner help. The table already runs that scenario with real processes. A
duplicate `rstest-bdd` feature would add no independent behaviour. Preserve the
existing BDD suite in the full gate. Keep the three focused `insta` snapshots
alongside semantic checks. No new output format, compile-time contract or
doctest arises.

There is no new business rule, ordering domain or pure dispatch algorithm.
Executable selection and actual argument forwarding depend on operating system
and Cargo behaviour. Neither a generated input range nor a model of the
launcher would establish executable identity. No `proptest`, Kani, Verus, proof
lemma, proof command or benchmark is warranted. Revisit this decision before
introducing any production selector. Never substitute assumptions or trusted
proof bodies for process evidence.

## Plan of work

### EP-M1 Deliver a reusable help fixture and prove regression sensitivity

After approval, record the starting commit and run the baseline below. Work
test-first in one milestone with three review checkpoints.

1. In `cargo-orthohelp/tests/cli_dispatch.rs`, retain the three case and
   snapshot names. Add a missing-tool control with an empty private search
   directory, the same isolated home and Cargo executable as the positive case.
   Put this test and unit cases under the `cargo_help` module. Require a
   completed non-zero lookup failure identifying the absent command and no tool
   usage. Ensure the positive case succeeds when the binary directory is
   supplied. Exercise a second, synthetic hyphenated name in
   command-construction unit cases without launching a second tool. Check the
   executable and ordered arguments for both routes. Demonstrate failure with
   the old hard-coded name or an omitted token before fixing it.
2. Extract the common invocation into
   `cargo-orthohelp/tests/cli_dispatch/cargo_help.rs`, a private test module
   imported by the integration target like `root_type_injection.rs`. Share one
   fixture across the injected and dispatched cases. Accept a binary path,
   name, Cargo path and deadline from the caller. Keep the route explicit, for
   example with two named methods. Return fallible process output so assertions
   remain in the test. Keep top-level help separate. Factor any common Cargo
   setup used by `run_cargo_dispatch` without changing the workspace directory
   or diagnostics of existing failure cases. Avoid parallel implementations of
   path setup.
3. Use `googletest` matchers for normal status and
   `pretty_assertions::assert_eq!` for expected versus actual usage with
   case-specific diagnostics. Preserve `usage_lines(&output)` and the existing
   snapshot call site. Run the fault experiment below, restore, then run all
   acceptance checks. Record the reuse convention in
   `docs/developers-guide.md`, the fixture boundary in
   `docs/cargo-orthohelp-design.md` and refresh the future-work statement and
   §4.17 in `docs/design.md`. Link the plan in `docs/contents.md`. No
   substantive architecture decision or user-visible change is expected. If
   either arises, stop for approval, an ADR linked from the design where
   substantive, and applicable `docs/users-guide.md`, translation and migration
   updates.

## Interfaces and dependencies

Resolve B using `fixtures::cargo_orthohelp_exe()` and Cargo using the absolute
build-time `env!("CARGO")`. Use structured arguments. For help only, keep a
fresh `tempfile::TempDir` alive through child cleanup, with an empty working
directory outside the checkout and private `CARGO_HOME`. Pass a child-only
`PATH` built with `std::env::join_paths` from the chosen directory. Remove the
matching `CARGO_ALIAS_ORTHOHELP` override for this name, set
`CARGO_NET_OFFLINE=true` last and retain required platform runtime variables.
Inject paths into setup. Use no ambient environment reads in the new helper.
Propagate invalid paths and setup errors with context. Use
`test_helpers::process::run_with_deadline` and the existing 480-second
per-child budget, capture and tree cleanup. Keep diagnostics bounded to the
case, status and relevant output excerpt.

Keep tool-specific usage in the caller. A future derive-based tool can expect
`Usage: cargo-<name> <name> [OPTIONS]`. When a second workspace binary adopts
the fixture, move the same tool-neutral implementation into `test_helpers` per
repository layout and migrate both callers together. Avoid a cross-package
source include that breaks packaged tests. `ortho_config_test_helpers` is
published, so any future exported surface requires separate review. Use
existing test dependencies only.

## Concrete steps

From the repository root in Bash, preserve each exit status and log. Run
commands sequentially. Start with the existing help table before editing.

```bash
set -euo pipefail
base=$(git rev-parse HEAD)
suffix="$(get-project)-$(git branch --show-current | tr / -)"
record_gate() {
    local action=$1
    shift
    "$@" 2>&1 | tee "/tmp/$action-$suffix.out"
}
dispatch=(cargo test --locked --offline -p cargo-orthohelp --all-features --test cli_dispatch)
record_gate baseline "${dispatch[@]}" help_output_matches_snapshots
```

Use a prepared toolchain and locked cache. If dependencies are missing, run
`cargo fetch --locked` outside the suite. Require all three baseline rows. Then
run the focused targets after wiring the fixture.

```bash
record_gate fixture "${dispatch[@]}" cargo_help
record_gate help "${dispatch[@]}" help_output_matches_snapshots
```

For the negative control, first ensure `cargo-orthohelp/src/main.rs` is clean.
Temporarily reject exactly the first argument `orthohelp` with exit 2 and a
distinctive diagnostic before normal parsing in `main`. Keep `--help` working.
Never stage the fault. Run the entire help table so both failures are
observable even when one fails first.

```bash
if record_gate reject-token "${dispatch[@]}" help_output_matches_snapshots; then
    fault_status=0
else
    fault_status=$?
fi
echo "Fault run status $fault_status"
git diff -- cargo-orthohelp/src/main.rs
```

A zero exit means the regression escaped detection. Require the flat row to
pass and both other rows to fail on expected 0 versus actual 2 with the seeded
diagnostic. Reject unrelated failures. Remove only the temporary hunk and
verify restoration with `git diff --exit-code -- cargo-orthohelp/src/main.rs`
even after an unexpected result. Resume only once the intended failure is
demonstrated.

```bash
record_gate restored "${dispatch[@]}" help_output_matches_snapshots
record_gate dispatch "${dispatch[@]}"
record_gate facade cargo test --locked --offline -p ortho_config --all-features --test cargo_entry_point
```

## Milestones and plateaus

EP-M1 covers both 8.3.4 invocation requirements through the two inner rows,
reuse through the synthetic-name cases and documented adoption path, and the
success criterion through the seeded rejection and restored run. The stable
deliverable is one gated test and documentation change. There is no production
rollout or independent prototype milestone.

## Validation and acceptance

Run the following sequential gates through `scrutineer` on the final candidate.
The planning-only change uses the first four and the diff check. For
implementation, verify focused checks first, then prepare the roadmap
checkboxes only once the deliverable and its evidence are complete. Repeat
affected gates on the final text before committing.

```bash
record_gate fmt make fmt
record_gate check-fmt make check-fmt
record_gate markdownlint make markdownlint
record_gate nixie make nixie
record_gate lint make lint
record_gate test make test
git diff --check "$base"
```

Require zero exits, positive test counts for every focused filter, all three
restored help cases green, unchanged snapshots and intact version, argument
rejection (2) and runtime failure (1) coverage. Inspect the complete diff.
Formatting checks cover Rust and pinned Markdown formatting. Markdown lint
includes spelling, and Nixie checks diagrams. Lint covers rustdoc, Clippy,
Whitaker and Python docstring coverage. Test includes warm-up, boundary
preparation, locked fetch, all-target/all-feature Rust tests and Python tests.
Rust doctests are separate and unaffected. Do not warm up a new nested build
for help. Record hosted platform results separately from local checks. No
special host experiment or human-run command is required.

## Tolerances (exception triggers)

Measure against the recorded pre-implementation `base`. Stage all intended
paths including new files, then use `git diff --cached --numstat "$base"`
before commit and `git diff --numstat "$base" HEAD` afterwards. Sum additions
minus deletions within each category independently. Exclude only ExecPlans. No
generated files are expected. Check temporary fault edits separately.

- Code covers tests and executable logic. Allow 200 net lines for fixture
  setup, two routes, controls and assertion changes, including 40 lines of
  contingency for platform handling. Keep each code file within 400 lines.
  Allow only the temporary uncommitted fault in production.
- Configuration covers manifests, lockfiles and workflows. Allow zero changes
  because all required dependencies and targets exist.
- Documentation covers remaining prose. Allow 80 net lines, including 20 for
  clarifying reuse and cross-links beyond the guide and status updates.

Stop before exceeding a limit, changing a public contract, adding a new
dependency or weakening a gate. Record evidence, options and trade-offs in the
decision log and await explicit owner direction.

## Risks

A locally installed tool or alias could hide a broken binary. Require the
empty-path control and fault experiment. A platform loader failure could look
like rejection. Require normal status and diagnostic evidence, preserving
platform-specific loader support. If isolation cannot meet those conditions,
stop and record the failing host and command. Do not skip that host.

## Idempotence and recovery

Each run owns fresh temporary state. Remove the fault before any retry.
Preserve logs with distinct action names, diagnose failures and rerun after
correction. Keep unrelated work intact. Revert a landed milestone by a new
revert of its commit, including the roadmap update. Never rewrite shared
history. Reconcile design, ADRs, tests and roadmap before marking complete.

## Progress

- [x] 2026-12-31 23:53 UTC. Confirmed baseline, prerequisites, prior tests,
  tool selection and specialist review.
- [ ] Obtain explicit owner approval before changing code.
- [ ] Complete EP-M1, record acceptance evidence and close 8.3.4.

## Surprises & discoveries

Both invocation snapshots already exist. The remaining risk is that the Cargo
row can exercise a different installation. The existing top-level snapshot
provides an independent positive control for the fault experiment.

## Decision log

- 2027-01-01. Following Wyvern reconnaissance and Cargo and fixture review,
  isolate lookup, preserve the three rows and prove sensitivity with a
  reversible fault. Keep the shared fixture private to the first package to
  avoid publishing a test API or introducing a packaging dependency.

## Artefacts and notes

Record the implementation commit, platform, toolchain, exact commands, exit
statuses, log paths, fault and recovery results, and category counts here or in
the implementation pull request. Never count a zero-test run, timeout or queued
check as evidence.

## Outcomes & retrospective

Planning only. The owner can say “Approve the 8.3.4 ExecPlan for
implementation.” Record explicit approval and change status to APPROVED before
execution. No implementation evidence or roadmap completion is claimed.

## Revision note

Initial draft incorporates lookup isolation and package-boundary review.
Implementation remains pending approval.

[8]: 8-3-3-evaluate-cargo-subcommand-wrappers-macro-attribute.md
[adr-0004]: ../adrs/adr-0004-cargo-external-subcommand-entry-point.md
[adr-0038]: ../adrs/adr-0038-reject-cargo-subcommand-wrapper-attribute.md
[clap]: ../clap-dispatch-and-ortho-config-integration.md
[reliable]: ../reliable-testing-in-rust-via-dependency-injection.md
[rust]: ../rust-testing-with-rstest-fixtures.md
[complexity]: ../complexity-antipatterns-and-refactoring-strategies.md
[custom]: https://doc.rust-lang.org/cargo/reference/external-tools.html#custom-subcommands
