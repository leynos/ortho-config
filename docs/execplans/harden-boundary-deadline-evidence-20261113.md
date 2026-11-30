# Separate the boundary suite's assertions from its wall-clock deadlines

> **Historical record, 2026-11-30.** This plan records work on branch
> `harden-boundary-deadline-evidence-20261113` (PR #688). The packaging lease,
> run guard and their regression suites were superseded by main's #772 before
> merge and are not in the tree; see [Supersession](#supersession-2026-11-30).
> Module and test references below describe the branch tip, `d07e7e93`.

## Purpose

The `boundary` integration target is the evidence that an application depending
on `ortho_l10n` alone never resolves the configuration facade, the derive
macros, Figment, or Clap. It was red on unmodified `main` whenever the host was
loaded, because the contracts that carry the assertions are bounded by one
shared 900 s allowance and nested Cargo's own caps, and a shared host spends
that allowance queuing.

The plan set out to separate the two things the suite conflates: **what is
asserted** (the dependency graph) and **how long a compile may take** (a
wall-clock bound). Deliverable one was to move every metadata-readable property
off the compile path; the survey found that the suite had already done so -
every graph fact resolves through `cargo metadata` - so the only compile in the
evidence path is `cargo package --verify`, whose claim *is* the compile. The
branch's answer was a cross-process packaging lease: the packaging runs once
per run instead of once per contract, and the compiles that genuinely *are* the
assertion keep explicit bounds whose diagnostics name the invocation and the
reason. Main's #772 later answered the same problem by moving the packaging
outside every contract's allowance; the measurements below are the argument for
that shape.

## Supersession, 2026-11-30

While PR #688 awaited review, main gained #772, "Prepare the boundary suite
before it is timed". That change implements the architectural move this plan
records as the only remaining lever under "Why D3 is not delivered": the two
verified `cargo package` invocations now run in `make boundary-prepare`, under
a hang guard rather than a per-test deadline, and publish a record bound to the
sources, the lockfile, the toolchain, the packaging recipe and the digest of
each archive and unpacked manifest. Timed contracts check that record and read
the roots; they no longer package at all.

The two designs occupy the same functions. Carrying the lease across the rebase
would have re-introduced packaging inside test processes, left #772's
preparation record unused, and replaced the newer `admit_prepared_set` path
with the older lazy one. The lease, the run guard, the completion record, the
shape scan and their regression suites were therefore dropped at the rebase
rather than reconciled, and this document is kept as the measured record of why
that shape was needed.

### Review dispositions, 2026-11-30

The last CodeRabbit round on the branch head raised three findings. The first
two corrected this document and are applied below; the third concerned code
that the supersession removed.

- **Test totals attributed the whole pass increase to the lease.** The measured
  result now separates the eight added regression cases from the shared tests,
  and states the shared change as the aggregate it is: 34 passed and ten failed
  after, against 26 and 18 before. Two follow-up rounds found the same claim in
  three more places - the D3 conclusion, the lock-wait discovery and the
  outcomes summary - and each is corrected the same way. The document no longer
  says which tests moved or that the lease caused a particular one to pass. The
  counts come from the two run summaries; the surviving logs retain the
  boundary target's output, not a per-test list, so no matched comparison is
  available and none is claimed.
- **`$(GATE_RUSTFLAGS)` inside a `sh` block is shell command substitution.**
  The recorded command is now `make boundary`, which expands the Makefile
  variable; the literal is called out as not pasteable into a shell.
- **The run-guard test repeated a `prepare` check instead of pinning
  `RUN_GUARD` storage.** Moot in the merged tree: the run guard and its tests
  were dropped with the superseded lease. The finding was valid against the
  branch, and its concern - a guard bound only to a local would release the
  process-lifetime lock early - is one reason the design was not carried across
  a rebase that has no process-lifetime lock to hold.

## Constraints

- Stay inside `ortho_l10n/tests/boundary*`, plus at most the `Makefile` /
  `.config/nextest.toml` / `tests/workflow_contracts` / `docs` needed to
  describe the mechanism.
- Do not change the `ortho_l10n` runtime to make its own boundary test pass.
- Do not weaken the contract: no deleted boundary tests, no `#[ignore]` in
  place of an assertion, no raised budgets to hide load, no retries.
- The number of asserted properties must not go down.
- Closure assertions must still run against a real dependency graph resolved
  by nested Cargo. The three consumer shapes and the source/packaged split must
  survive.
- No new `allow`, no `expect`/`unwrap` in fixtures. The runner's
  queue-wait-vs-hang attribution and its bounded output tail must not be lost.
- Preserve `budget.rs`'s module-comment reasoning: a per-test allowance
  smaller than nextest's, so a later call reports rather than being replaced by
  nextest's timeout.

## Status

Closed, superseded by #772. On the branch, the cross-process packaging lease
(D1) and its regression contract (D4) were delivered and validated; the suite
was **not green** - the shared tests went from 18 failures to ten, and those
ten were the starvation mechanism D3 identified but could not remove within a
contract's allowance. D3's conclusion, that the cold fill must move outside
every contract's allowance, is exactly what #772 then did. The sections below
record what was measured on the branch, what was tried and reversed, and why
the branch's implementation was dropped at the rebase.

### Review convergence on the branch, 2026-11-22

Five rounds of CodeRabbit findings on the rebased head, all valid and all
repaired with mutant-proven fixtures:

- the nextest wait named the lease rather than the run guard, at a second site
  the first correction missed;
- the call matcher pinned the first argument's spelling, then required `(` on
  the same line, then required it with no whitespace, then rejected a call as a
  function's first statement because `fn` was in its four-word window;
- two CodeScene findings: duplicated cases, and a string-argument ratio that
  the matcher's own signature pushed back over the threshold.

Each fix was proved non-vacuous by reverting it and watching exactly the new
fixture fail, then restoring byte-identically. The scan is now line-spanning,
requires `fn` immediately before the callee, and reports 10.0 on `cs review`.

At `8bc8b6e2` both required checks pass, CodeScene passes, and the local gates
(`check-fmt`, `lint`, `typecheck`, `spelling`) pass. Review request `f086bf6d`
is queued for the final inspection.

### Gate status on the rebased head

`make check-fmt`, `make lint` (rustdoc, Clippy and Whitaker) and
`make typecheck` pass. `make test` is long enough to outlast a two-hour command
cap on this host, so it was recorded in its phases after one full run showed
where it splits. On the branch, and again on the documentation-only head for
2026-11-30, the phases are:

- `test-warmup` — passes once the `cargo-orthohelp` bridge target is warm. On a
  fully cold tree the first attempt failed four `golden_tests` agent-context
  cases at their own 480 s command deadline, under a 22.87 load average and a
  compile queue of 40 to 150 crates; the boundary preparation and the seven
  cases share one `target/orthohelp` directory that CI serializes through the
  `orthohelp_cache` nextest group and plain `cargo test` does not. Run serially
  with the gate's flags, all 41 `golden_tests` cases pass in 328.78 s, which is
  the evidence that the cases are sound and the deadline was load.
- `boundary-prepare` — passes, in 1,802.27 s under the same load. It repackages
  unconditionally, so it is the phase that makes two consecutive whole runs
  exceed the cap.
- `cargo test --all-targets --all-features --no-fail-fast` — passes: 105
  binaries, 123 `test result: ok` lines, no failure.
- the Python phase — passes: 128 passed, 5 skipped.

A prior attempt also left a `target/orthohelp-bridge-build.in-progress` marker
from the killed child of a deadline failure. Its error names the recovery, and
that recovery was followed: the named pid was gone and no build from this
worktree remained before the marker alone was removed. A stale marker makes
every later run fail in 0.09 s with the recovery message, which is worth
recognizing by sight.

### Rebased onto main, 2026-11-21

The branch was 26 commits behind `origin/main` and conflicted in exactly one
file. Main had independently split `build_packaged_set`, extracting
`run_packaging_invocations` and `packaged_roots`; this branch had added the
lease inside the same function. Both changes are wanted, so the conflict was
resolved per site rather than by picking a side: main's two helpers are kept,
and the lease's `prepare`/`package_under_lease` sequence sits inside main's
`build_packaged_set` shape.

The first resolution left a stray `}` after `packaged_roots`, which a clean
rebase exit status did not reveal. It was found by diffing the replayed file
against the pre-rebase branch and reading the hunk, and removed before the tree
was compiled. All 14 commits replayed; every file this branch owns is
byte-identical to its pre-rebase content except the three main also changed.

### Measured result, same host, same command

`make boundary`, both runs on this host under contention, before and after the
branch's lease:

| Run                 | Log                                                                   | Passed | Failed | Ignored | Total | Elapsed  |
| ------------------- | --------------------------------------------------------------------- | ------ | ------ | ------- | ----- | -------- |
| before (`50285096`) | `/tmp/boundary-before-harden-boundary-deadline-evidence-20261113.out` | 26     | 18     | 10      | 54    | 907.74 s |
| after (`5967a09b`)  | `/tmp/boundary-after-harden-boundary-deadline-evidence-20261113.out`  | **42** | **10** | 10      | 62    | 908.29 s |

The two runs do not contain the same tests, so the totals alone do not show
what the lease changed. The after-run is eight tests larger: 62 - 54 = 8, the
lease's own regression cases (D4), all of which pass. Of the **44 tests present
in both runs**, 26 passed and 18 failed before, and 34 passed and 10 failed
after. The net change across the shared tests is therefore eight more passes
and eight fewer failures, not the sixteen-test gap between the pass columns.

The aggregate counts do not say which tests changed or why. The surviving logs
hold the boundary target's summary lines, not a per-test list, so no matched
comparison establishes that a particular test moved from failure to pass. The
expected mechanism - contracts that previously exhausted the allowance waiting
behind repeated packaging and now finish inside it - is an inference from the
mechanism, not an observation. The run is bounded by the same 900 s shared
allowance either way. No test was deleted, ignored, or given a larger budget.

The residual ten decompose as:

| Cause                                                     | Count | Reading                                  |
| --------------------------------------------------------- | ----- | ---------------------------------------- |
| `cargo package` killed at a **22 s** remainder            | 6     | the pair ran but its allowance was spent |
| `cargo test --all-targets` killed at an **8 s** remainder | 1     | same, for a consumer build               |
| `cargo metadata` exhausted 900 s waiting on a sibling     | 1     | never started                            |
| a negative control wrapping the same blocked metadata     | 1     | never started                            |
| the serialization probe                                   | 1     | its subject is the wait                  |

The packaging pair did run - the log holds six `Verifying ortho_l10n` lines,
where the baseline began none - so the suite moved from "packaging never
starts" to "packaging runs and is cut at a named remainder". Those six lines
are one cached stderr tail, not six starts (see the mechanism below), so they
are evidence that the step began, not that it ran repeatedly. What failed is
that one pair still exceeds what a contract can be given, which is the D3
problem and not a lease problem.

### The residual mechanism, named

Nine of the ten residual failures are the same defect, and it is not the lease.
The tenth is the serialization probe, which fails because the same starvation
keeps its sibling holding the lock, so it is a victim rather than a distinct
cause:

1. One packaged contract wins `PACKAGED`'s `OnceLock` and starts a cold
   `cargo package --verify`, which needs 802 s on this host. The other five
   packaged contracts never reach `prepare` at all: they block on that
   `OnceLock` initialization, not on the lease, for their whole allowance.
2. That one caller's own clock starts at `Budget::new`, and the cold pair is
   a `cargo package` run beneath the nested-Cargo mutex. The remainder it is
   given is what is left of its 900 s `SCENARIO_ALLOWANCE` after everything
   queued ahead of it inside that mutex - which, after 440 s of
   `PACKAGE_DEADLINE` and the rest, is about **22 s**.
3. Its `cargo package` is therefore bounded to that remainder and killed. The
   error names the allowance, and `roots` caches the formatted failure, so the
   same text is then reported by every packaged contract waiting on the same
   `OnceLock`.
4. The contracts that never reach packaging at all - one `cargo metadata`
   contract and one negative control - exhaust their allowance while queued
   behind the same cold fill inside the nested-Cargo mutex, so their error
   names a metadata wait rather than a packaging one.

That is why six tests report the identical `22 second deadline` string: it is
one failure, replayed from `roots`' cached error. The same cache explains the
six `Verifying ortho_l10n` lines, and they must not be read as six starts: each
sits exactly seventeen lines into its own `Error:` block, which is one stderr
tail replayed six times rather than six invocations that each began and died.
So what the after-run proves against the baseline's zero is that packaging
started and was cut at a named remainder, not that the lease serialized six
attempts. A single cold pair still exceeds one contract's whole allowance, so
serializing *arithmetic* cannot make it fit. The baseline never began a
packaging invocation at all, which is why "twelve invocations the unleased
suite would make" is a count derived from the contract list rather than read
from a log.

### The cost is real, and warming the boundary target does not avoid it

The three measured invocations in `/tmp/warm-measure.log` all succeeded
(`rc=0`), and the timings look like a cold-start curve:

| Invocation                                       | Wall time | `Compiling` lines |
| ------------------------------------------------ | --------- | ----------------- |
| `cargo package --verify` (`ortho_l10n` + facade) | 802.0 s   | 122               |
| `cargo package --verify` (`ortho_config_macros`) | 341.8 s   | -                 |
| the first invocation again, immediately after    | 88.2 s    | 2                 |

They are not one, and the timestamps say why. The 802 s run started at 02:08
against a packaging target whose `debug/build` was already populated at 01:21,
so it was *not* filling a cold target: it compiled 122 crates anyway. The 88.2
s repeat was fast only because the run immediately before it had just written
the fingerprints it keys on.

The reason is the target directory. The packaging step sets `CARGO_TARGET_DIR`
to `target/localization-boundary/packaging-target`, and
`cargo package --verify` honours it: the 122 crates land in that target's
`debug/build` (531 MiB of build output is still there), not in the workspace
`target/debug`. The log's
`Compiling ortho_l10n v0.10.0 (…/target/package/ortho_l10n-0.10.0)` form names
the *unpacked source root*, which is where Cargo reads the crate from, not
where it writes the objects.

So the 802 s was not a cold *target*: the target was populated at 01:21 and the
run still compiled 122 crates. What the 88.2 s repeat demonstrates is that the
fingerprints Cargo keys on had been written by the immediately preceding run
and the second run found them. That makes the fill a property of the sequence,
not of the calendar: the nested Cargo inherits `RUSTFLAGS`, so a target warmed
under different flags is reprocessed whole, and the suite cannot rely on a
warmth it does not control. The precise reason the 01:21 population did not
satisfy the 02:08 run is not recorded in the surviving log, so it is stated as
an observation rather than attributed to one flag change.

The residual is therefore exactly what it looked like: the pair costs 1,144 s
on this host against a 900 s per-contract allowance and a 960 s nextest
allowance, and no ordering or warming of the suite changes that reliably. It
follows that a warm-up step would not be a repair - it would only move the same
802 s earlier, and would still be lost whenever the target is cleaned - so the
only remaining lever is to stop charging the fill to a contract at all. That is
the architectural change this plan recorded as undelivered; #772 delivered it as
`make boundary-prepare`.

## Baseline (established before any change; do not re-derive)

Two baselines are recorded, because `make boundary` and CI run the target
differently. Neither is a closure assertion failing.

### `cargo test` (what `make boundary` runs)

Command:

```sh
make boundary
```

The target expands `$(GATE_RUSTFLAGS)` from the Makefile and runs the equivalent
`cargo test -p ortho_l10n --test boundary`. The literal `$(GATE_RUSTFLAGS)` is
Make syntax, not shell syntax: pasted into a shell it would be command
substitution, and a missing command would leave `RUSTFLAGS` empty rather than
fail the run.

Result on `50285096`, preserved at
`/tmp/boundary-before-EVIDENCE-preserved.out`:

```text
test result: FAILED. 26 passed; 18 failed; 10 ignored; 0 measured; 0 filtered out; finished in 907.74s
EXIT:101
```

They decompose into:

- 6 x `allowance was exhausted while cargo package for ortho_l10n ...`;
- 9 x `... waited for a sibling nested Cargo invocation to finish`;
- 1 x a `cargo test --all-targets --all-features` that exceeded a 202 second
  deadline - the remainder of its allowance - and was killed with its process
  tree; its stderr was `Blocking waiting for file lock on package cache`;
- 2 x the `serialization_probe_tests`, which time out because the sibling they
  wait for is a 440 s packaging invocation.

### nextest with the `boundary_packaging` group (what CI runs)

Command:

```sh
cargo nextest run -p ortho_l10n --test boundary --offline --no-fail-fast
```

Log: `/tmp/boundary-nextest-before.out`. This run is the one that answers the
question the design turns on, because the group serializes the binary: a
packaged contract runs alone, so the packaging cost is not hidden behind
concurrency.

Observed on 2026-11-14:

| Test                                                        | Outcome | Elapsed   |
| ----------------------------------------------------------- | ------- | --------- |
| `closure::packaged_runtime_consumer_has_no_facade_closure`  | FAIL    | 440.039 s |
| `closure::workspace_runtime_consumer_has_no_facade_closure` | FAIL    | 440.115 s |

Both failed at the fixture's own bound, not at nextest's 960 s allowance. The
first is the packaging invocation
(`cargo package for ortho_l10n, ortho_config`, PID 3732390, started 01:17:39)
killed at 440 s while still in `Verifying ortho_l10n`; its captured tail ends in
`Compiling intl-memoizer v0.5.3` and never reaches a compiler diagnostic of
its own. The second is `cargo test --all-targets --all-features` for the
workspace runtime consumer, killed at the same bound.

**The packaging invocation count is 2 per contract, up to 12 per run.** Six
contracts call `prepare_packaged_set`, each in its own process, so the
process-local `OnceLock` is empty at every entry and each contract runs both
invocations. Under the `boundary_packaging` group those pairs are sequential,
not concurrent, so the run performs up to six cold verifications of the same
sources — not one shared cost.

## Mechanism (measured, this host)

- A fixture root rendered with no `Cargo.lock` pays a full resolver pass on
  every nested `cargo metadata` / `cargo test`: 112.5 s cold on a fresh root
  and 189.38 s on a leftover root, against 0.3 s warm.
- `cargo package --verify` compiles the whole closure and unpacks each
  `.crate` into `package/<name>-<version>/`. That unpacking is what every
  consumer and manifest contract reads.
- `cargo package --no-verify` writes `package/<name>-<version>.crate` in
  0.59 s for all three crates. It does **not** unpack.
- A `.crate` is a plain gzip tar whose entries are all regular files; the
  root directory is `<name>-<version>/` and contains the normalized
  `Cargo.toml`, `Cargo.toml.orig`, `Cargo.lock`, `src/`, and `locales/`.
- The normalized `Cargo.toml` inside an archive is byte-identical in content
  to what `--verify` writes unpacked, because it is the same normalization.

## Design

The suite conflates two things, and the fix is to stop conflating them:

- **what is asserted** - a dependency fact about the release; and
- **how long a nested build may take** - a wall-clock bound on a compile the
  assertion needs only as *corroboration*.

A property that can be read from a resolved document needs no compile and
cannot time out. A property whose evidence genuinely is "this built" keeps a
compile and an explicit bound. What must not happen is one shared allowance
being the thing that decides whether either is reported.

### What the baseline actually decomposes into

The `cargo test` baseline's 18 failures are **not** 18 missing assertions. They
are two distinct starvation mechanisms:

| Mechanism                                              | Count | What it proves                                |
| ------------------------------------------------------ | ----- | --------------------------------------------- |
| Sibling wait on `NESTED_CARGO`, `cargo metadata`       | 9     | nothing - the resolve never ran               |
| Sibling wait on `NESTED_CARGO`, `cargo package`        | 6     | nothing - the packaging never ran             |
| A 440 s cap clamped to the 202 s left in the allowance | 1     | nothing - the child was killed while queueing |
| The serialization probe's own subject                  | 2     | their subject is the wait itself              |

Every one of the first three is a *starvation* failure, and the fix is not a
bigger number: it is that `cargo metadata` in a rendered fixture must not queue
behind a 440 s packaging invocation at all, and that a contract's sequence of
nested calls must not be sized as one allowance.

### D1. The cross-process packaging lease (implemented on the branch; dropped at rebase)

Six contracts call `prepare_packaged_set`, each in a process of its own, each
thus emptying the process-local `OnceLock` and running both invocations. The
`boundary_packaging` test group serializes them; it does not deduplicate them.

A lease file beside the packaging target is locked exclusively for the whole
packaging step, and the unpacked roots are recorded complete only once both
invocations succeed. A contract that finds this run's record reads the roots
without packaging. The record names `NEXTEST_RUN_ID`, so reuse is scoped to one
run and no wider: a later run may be reading different sources, and nothing
here can cheaply prove otherwise.

Measured with compile admission bypassed (`env -u RUSTC_WRAPPER -u RUSTDOC`),
`/tmp/warm-measure.log`:

| Invocation                                               | Wall time |
| -------------------------------------------------------- | --------- |
| `cargo package --verify` (`ortho_l10n` + `ortho_config`) | 802.0 s   |
| `cargo package --verify` (`ortho_config_macros`)         | 341.8 s   |
| the first repeated with warm caches                      | 88.2 s    |

**This is the honest limit of D1.** The pair costs 1144 s cold on this host
with zero admission queueing, which cannot fit the 960 s nextest allowance for
one test. The lease removes the six-fold repetition - the suite's packaging
cost becomes one pair instead of six - but it cannot by itself make the suite
green. It is a necessary reduction, not a sufficient one.

### D2. Deleted: `--no-verify` plus a bespoke unpacker

An earlier version of this plan proposed `cargo package --no-verify` followed
by an in-process tar/gzip extraction into `package/<name>-<version>/`. The
measurements supported it (the archives are byte-identical, and `--no-verify`
costs 4.26 s for all three crates).

It was **designed, implemented, and then deleted** against this repository's
own rule, `docs/developers-guide.md`:

> **Do not remove `--verify` to get past a packaging failure.** It is the step
> that unpacks each `.crate` into the `package/<name>-<version>/` root every
> consumer and manifest contract reads.

The rule anticipates exactly the reasoning the plan was making. Even with the
property accounting shown above, removing `--verify` trades a *build* fact for
a convenience one, and the repository has decided that trade is not available.
`unpack.rs` and the `tar`/`flate2` manifest change were reverted in full.

### D3. Provenance without executing a compile: what is genuinely available

The task requires preferring resolved metadata over a compile. The honest
accounting of what each packaged contract needs:

- **`manifests::*` (4 contracts).** These read `Cargo.toml` as TOML from the
  unpacked root. They need the *normalized manifest text*, which only
  `cargo package` produces. They do not compile anything themselves; their
  entire cost is the packaging that precedes them.
- **`closure::packaged_runtime_consumer_has_no_facade_closure`** and
  **`consumer::every_packaged_consumer_shape_builds_and_tests`.** These resolve
  and build foreign consumer roots from the packaged sources. The build is the
  assertion here - "a stranger can depend on this and it compiles" is the claim
  - so the compile stays and keeps an explicit bound.
- **`closure::*` workspace contracts.** Assertions over resolved metadata, and
  *already* metadata-only: `workspace_metadata` runs
  `cargo metadata --format-version=1 --all-features --filter-platform
  host-tuple`,
  and `FixtureCargo::resolve_metadata` parses the same subcommand's output.
  There is nothing here to move off a compile, because no compile is in the
  evidence path. The only cost these have is the shared `NESTED_CARGO` mutex,
  which is serialization rather than compilation.

That survey changes D3's conclusion. Once the workspace contracts are seen to
be metadata-only already, the assignment's "if a property can be asserted from
the resolved package graph, it needs no compile" has no unsatisfied instance:
every property in the suite either *is* a resolved-graph fact, or is
`cargo package --verify`'s own compile - "the archive cargo just wrote unpacks
and builds". The remaining cost is not a misplaced compile. It is the price of
the packaging claim itself, and D3 can only be about who pays it.

#### What D3 would have had to redistribute

The measurement above was expected to narrow D3 into a redistribution of cost.
The properties the packaged contracts assert would not change - no contract
moves to metadata that was not already asserting a metadata fact - and only the
*who pays* would move:

- **The cold verification stops being inside a contract's allowance.** It is
  the packaging target's first fill, and it is a property of the target rather
  than of any contract. Paying it from the contract that happens to arrive
  first makes that contract's verdict depend on how warm the target was, which
  is exactly the conflation this plan exists to remove.
- **The four `manifests::*` contracts keep their compile.** They read
  `Cargo.toml` as TOML from an unpacked root, and that root is the unpacked
  `--verify`, which nobody may bypass. What changes is not their evidence but
  who pays for producing it.
- **What does not change.** The consumer contracts still build their roots; the
  consumer's build is the claim. No test is deleted, ignored, or retried, and
  no budget is raised to absorb load.

#### Why D3 was not delivered on this branch, and what it would take

Two candidate repairs were tested against the constraints and both fail on
arithmetic rather than on taste:

- **Restart the allowance after the lease wait.** Rejected. A contract that
  waited 878 s and then packed for 440 s would spend 1,318 s inside a 960 s
  nextest allowance. nextest would stop the test first, and the error naming
  the invocation - the one thing `budget.rs` exists to protect - would never be
  printed. The clamp is correct; it is what the clamp *reports* that is thin.
- **Let the four `manifests::*` contracts read only invocation 1's output.**
  Rejected as a property change, not a cost change. Three of the four read
  `ortho_l10n` and `ortho_config` alone, which invocation 1 produces, but
  `packaged_manifests_carry_no_path_dependencies` iterates [`PACKAGED_CRATES`]
  and needs all three. Splitting the set so a contract can assert "these
  manifests are normalized" while `ortho_config_macros` has not been packaged
  weakens the claim from "the packaged set is whole" to "the part I looked at
  is whole". That is a smaller property, so the assignment's "the number of
  asserted properties must not go down" forbids it.

What the numbers actually require is that the cold fill happen **outside every
contract's allowance** - a warm-up step before the suite, or a bound sized for
a cold fill rather than a warm one. Both change the suite's architecture: the
first adds a prerequisite the Makefile and the nextest override would have to
carry, and it only helps while the target survives; the second raises a budget
to absorb load, which the assignment explicitly forbids. Neither is available
without a decision the assignment did not delegate, so D3 stops here and is
reported rather than improvised.

This is not a regression the lease introduced. The baseline on unmodified
`main` failed these same six contracts, with
`the boundary contract's 900 second allowance was exhausted while cargo package
… waited for a sibling nested Cargo invocation to finish`:
on `main` they never started packaging at all. The lease moved the failure
from "never ran" to "ran and was cut at a named remainder", which is a real
diagnostic improvement. It did not, and could not by arithmetic, turn the suite
green. The higher pass column belongs to the lease only in part: eight of the
62 after-run tests are the lease's own regression cases, which have no
before-run counterpart, and across the 44 shared tests the net change is eight
more passes (26 to 34). Which shared tests moved is not recorded.

### D4. Regression contract (implemented on the branch; dropped at rebase)

`lease_tests.rs` pins, as `#[rstest]` cases plus one `proptest`:

- a record for this run is reused; a record for another run is not;
- with no run scope, no record is written and none is trusted;
- a held lease is reported as a wait naming the lease, never taken twice, and a
  free lease is picked up well inside one poll interval;
- a cleared record is not reused;
- a record that exists and cannot be read is reported as an error rather than
  read as "not complete";
- the reuse rule itself, as a property over arbitrary scopes, record contents
  and presence, so a prefix, a suffix, a case variant, the empty string and a
  missing scope all refuse.

`lease_shape_tests.rs` adds the two structural claims - the suite enters the
packaging boundary from exactly one call site, and the lease protects the set
the contracts read - matched as *call expressions* rather than bare names, so a
doc comment or an import cannot satisfy them.

The count is no longer stated as "8 cases": it grew during review and a figure
in prose is one more thing to keep true by hand.

That contract was extended in review, when CodeRabbit's `Testing (Overall)`
pre-merge row observed that the post-lease re-check had no test at all:
deleting the re-check left every case green. The gap was real, and it is the
core cross-process saving - a waiter's first check happens before the holder
records anything, so only the re-check under the lease can tell it the work is
done. It is now covered by
`a_waiter_that_wins_the_lease_after_the_record_reuses_the_roots`, which fails
when the re-check is removed.

Two further gaps from the same row and from `Unit Architecture` are now closed:

- `package_under_lease` in `roots.rs` takes the packaging work as a closure, so
  `roots_tests.rs` can assert the clear-before/record-after ordering and the
  no-record-after-failure guarantee without running `cargo package`. Swapping
  the two statements, or recording before the step, now fails.
- `record_matches` returns `Result`, and `clear_record` propagates its removal
  error, so an unreadable or unremovable record is reported rather than
  silently read as "not complete". `record_complete` and `clear_record` take
  `&PackagingLease`, which puts "the lock is held" in the signature.

The `Unit Architecture` finding's fifth point - that the reuse path creates the
target directory before checking the record - was addressed by making the
create conditional in `open_target`, so a contract that finds the roots
complete opens a directory rather than creating one. The literal remedy,
checking the record before any directory handle exists, is not expressible:
reading a record needs a handle to the directory holding it.

A second review round closed the remaining points of the same two rows.

- Mixed responsibilities (`Unit Architecture` point 4). The record's
  persistence - write, clear and both reads - moved to `package_set/record.rs`.
  `lease.rs` keeps acquisition only, and the module doc says which is which and
  why the two questions ("is another process packaging" versus "did this run
  finish") are separate. `run_scope` moved to `roots.rs`, the composition edge,
  so no library-side module reads the environment.
- Source-text tests (`Unit Architecture` point 6, `Testing (Overall)` gap 3).
  The needles are now call expressions, `prepare(guard, &target` and
  `package_sources(repository`, rather than bare names, so a doc comment, an
  import or a definition cannot satisfy them. The lease test also requires the
  unpacked roots to be derived from the leased target, which ties the lock to
  what the contracts read.
- The run guard is now a *parameter* of the reuse decision
  (`Unit Architecture`, second round). `prepare` takes `&RunGuard`, so the
  arrival check that reads the record with no lease held cannot be reached
  without the lock. Before this the guard was acquired in `roots.rs` and parked
  in a `static OnceLock`: correct at runtime, but the invariant was a
  convention no signature required, which is exactly the rule `record.rs`
  already applies to the lease. A probe confirmed the compiler now rejects a
  guardless call (`E0061: argument #1 of type &RunGuard is missing`).
- The constant-only poll-interval case is replaced by behaviour:
  `a_free_lease_is_taken_within_the_poll_bound` bounds the time to take a free
  lease at two seconds, which fails a waiter that sleeps for the deadline
  rather than one that is briefly descheduled. The interval keeps its own bound
  in `lease_shape_tests.rs`, and both are cited from the constant's doc.
- A record that exists and cannot be read is now covered by
  `an_unreadable_record_is_reported_rather_than_treated_as_absent`, which makes
  the record a directory so every platform refuses the read with something
  other than `NotFound`. Reverting `read_unlocked` to `is_ok_and` fails it and
  nothing else.
- The `Testing (Property / Proof)` warning asked for `proptest`, and the table
  of six hand-picked scopes did not satisfy it. The relation is now stated as a
  property over arbitrary `Option<String>` scopes, arbitrary record bytes and
  `bool` presence: a record is reused if and only if it exists and the bytes
  equal a scope that was actually given.

All five repairs were proved non-vacuous by mutation: removing the re-check
fails only the waiter case; swapping clear after packaging fails the two
ordering cases; never recording fails the two record cases; and treating a read
failure as absent fails only the unreadable-record case. Every mutation was
restored and verified byte-identical with `cmp`.

One remedy in the review is deliberately not followed literally. It asks for
the waiter's reuse to be driven through `prepare`. That is vacuous: with the
record already present `prepare` returns `Reused` at its arrival check and
never reaches `claim`, so the case would pass with the re-check deleted. The
case drives `claim`, which is where the re-check lives and the only seam that
discriminates the two implementations; the test's doc says so.

A third round found the remaining hole, and found it precisely. Every case then
in `lease_tests.rs` starts at an *edge* of the lease's life:
`a_held_lease_is_reported_as_a_wait` uses a spent deadline, so the refusal is
reported without looping, and `a_free_lease_is_taken_within_the_poll_bound`
starts with the lease already free. Neither drives the polling loop under
contention, so a `prepare` that refused contention immediately - or one that
slept until the deadline - passed both. `contention_tests.rs` now starts a
waiter in a second thread behind a lease held in this process and observes it
there:

- `a_waiter_behind_a_holder_takes_the_step_once_it_is_released` proves the
  waiter is still waiting after a window of five poll intervals, releases the
  holder, and requires `Prepared::Owned` within the hand-off bound. This is the
  case that was missing: the hand-off on release, observed from the waiting
  side.
- `a_waiter_reuses_the_roots_the_holder_records_while_it_waits` records through
  the holder and requires `Prepared::Reused` *without* releasing it. This is
  the saving in its strongest form and it corrects a claim in the earlier
  disposition: `prepare` re-reads the record at the top of every iteration, so
  a waiter can and should be answered by the record while the holder still owns
  the lease. Saying it must not return before release was wrong, and the case
  pins the correct behaviour instead.

Both cases hold the lease in the test's own process, which models a second
process on both platforms for two different reasons: Unix locks are held per
open file description, so a second open contends, and Windows denies every
other open of the file outright.

Two mutations size the pair, and each isolates one defect:

- Reporting the contention refusal at once makes **both** new cases fail, while
  all 12 pre-existing lease cases stay green - the exact claim that the
  existing suite did not reach the polling loop.
- Reading the record only on arrival, never inside the loop, fails **only**
  `a_waiter_reuses_the_roots_the_holder_records_while_it_waits`, while the
  hand-off case stays green. So the pair is not one test written twice.

Both mutations were restored and verified byte-identical with `cmp`.

The window has a limit, and it is stated rather than papered over. The start
signal is sent immediately before `prepare`, so on its own it proves the thread
entered the call, not that it had reached the lease attempt. A thread
descheduled for the whole window would read as waiting. What closes the gap is
the mutation evidence, not the timing: refusing contention on first sight fails
both cases, so the assertion does discriminate the loop. A future change that
made the thread yield before its first attempt would weaken this, and the
mutation check is the thing to re-run if that ever happens.

## Progress

- [x] Baseline established; decomposed into the starvation mechanisms above.
- [x] D1 lease implemented on the branch, wired through `roots`/`mod`/`closure`,
      exempted in `dylint.toml`, and covered by regressions in `lease_tests.rs`,
      `contention_tests.rs` and `lease_shape_tests.rs`. **Dropped at rebase**
      when #772 superseded it.
- [x] D2 (`--no-verify` + unpacker) designed, implemented, and deleted against
      the developers' guide.
- [ ] D3: move the metadata-only workspace closure assertions off the compile.
      **Not delivered by this branch, and not deliverable within a contract.**
      The survey below found no property that a compile uniquely proves twice;
      the suite's metadata assertions already use `cargo metadata`. What the
      compile in the after-run is spent on is `cargo package --verify`, whose
      whole purpose *is* the compile, and the pair costs 1,144 s measured
      against a 900 s allowance. See "Why D3 is not delivered". Delivered
      instead by #772, which moved the fill outside every timed contract.
- [x] D4: regression contract on the branch. `lease_tests.rs`,
      `contention_tests.rs` and `roots_tests.rs` pinned the reuse scope, the
      lease, the record lifetime and the wait itself, and
      `boundary_packaging_test.py` proves the deadline arithmetic from source
      so a budget can never be raised past the nextest allowance silently. The
      lease regressions were dropped with D1.
- [x] After-run on this loaded host with contention present in the log:
      `/tmp/boundary-after-harden-boundary-deadline-evidence-20261113.out`,
      42 passed / 10 failed / 10 ignored in 908.29 s against the baseline's
      26 / 18 / 10 in 907.74 s at the same wall clock. Of the 44 shared tests,
      34 passed and ten failed against 26 and 18; the other eight of the 62
      total are the lease's own cases.
- [x] Gates, sequentially.
- [x] Documentation of the lease in the developers' guide on the branch. Deleted
      at rebase with the lease; #772 documents the preparation model instead.
- [x] Review rounds: the post-lease re-check, the record ordering and the
      failure behaviour were each covered by a case that fails when the code is
      broken. Superseded with the code.

## Surprises and discoveries

- **The suite's red is the mutex as much as the packaging.** All 18 baseline
  failures are nested Cargo calls that never started because a sibling held
  `NESTED_CARGO`; classifying them by the invocation the error names gives six
  `cargo package`, seven `cargo metadata` (five direct, plus both negative
  controls, whose "did not behave" wraps the same blocked metadata call), three
  `cargo test` for the consumer builds, and two serialization probes whose
  sibling never releases the lock. Twelve of the eighteen are therefore waiting
  for a lock rather than packaging, so the lease - which only removes repeated
  packaging - cannot turn the suite green even with an unlimited budget. That
  is consistent with the aggregate: the pass column rose by a net eight across
  the shared tests (26 to 34), not by all eighteen, and the remaining eight of
  the after-run's 42 passes are the lease's own regression cases. Which shared
  tests changed is not recorded in the surviving logs, so this is the shape the
  counts allow rather than a matched comparison.
- **The fill is a sequence property, not a cold-start one.** The 88.2 s repeat
  of the 802 s invocation looked like a cold-start curve, and the plan first
  read it that way. The timestamps refute that: the 802 s run began at 02:08
  against a packaging target whose `debug/build` was populated at 01:21, so the
  target was already warm and it compiled 122 crates regardless. The 88.2 s
  repeat was cheap because the run immediately before it had just written the
  fingerprints Cargo keys on. Warming the target before the suite would only
  move the same work earlier, and a cleaned target loses it again, so the cost
  is a property of the sequence rather than of the calendar.
- **The packaged lock is not a different graph.** An earlier draft of this plan
  claimed `--verify` resolved `displaydoc` 0.2.5 against the workspace's 0.2.7
  and `memchr` 2.7.6 against 2.8.3. Comparing the unpacked roots' `Cargo.lock`
  with the repository's shows zero packages that differ by name and version:
  the packaged lock is a strict subset at identical versions. That claim was
  wrong and is recorded here so it is not reintroduced.
- **The wait charged to the packaging that follows it is the nested-Cargo
  mutex, not the lease.** An earlier draft of this section said the lease's
  wait produced the 22 s and 8 s kills: a contract polling the lease for 878 s
  would win it with a 22 s remainder, and the cold fill would be clamped to
  that. That reading does not survive the measurement. `make boundary` runs
  `cargo test`, one process for the binary, and `prepare_packaged_set` reaches
  `build_packaged_set` through `PACKAGED.get_or_init`, which caches the
  `Result` - failures included. Only the caller that wins the `OnceLock`
  initialization calls `prepare` at all; every other packaged contract blocks
  on that initialization and then receives the same cached answer. So at most
  one contract per process can be polling the lease, and the other five are
  waiting on the cache. The after-run's six identical `22 second deadline`
  blocks confirm it: their captured stderr tails are byte-identical at 1,180
  bytes, which is one failure replayed through the cache, not six independent
  packaging attempts each clamped to the same remainder. What a contract spends
  its allowance on before that point is `serialize`'s wait for `NESTED_CARGO`,
  which `Budget::expired_while_waiting` and the two
  `waited for a sibling nested Cargo invocation` errors name directly, and which
  `process.rs` already charges correctly by computing the child's bound only
  after the wait has ended. The lease wait is real but is nextest's
  cross-process case, where each contract is its own process and does reach
  `prepare`; it is not what the single-process `make boundary` measurement
  shows. In that cross-process case the first wait a contract meets is the run
  guard, not the lease: `build_packaged_set` calls `hold_run` before `prepare`,
  so a process arriving while another holds the guard waits there and reports
  that contention, and only reaches the lease once the guard is its own.
- **The six `Verifying ortho_l10n` lines are one tail, not six starts.** The
  baseline log holds none, so packaging did start under the lease, but the
  count of those lines is the count of cached error replays rather than of
  invocations. The after-run is evidence that the packaging step ran; it is not
  evidence of six of them.
- **The four `packaged_*` manifest contracts compile nothing yet would each pay
  the whole packaging cost under nextest**, because each runs in its own
  process and would otherwise empty the process-local cache to reach a file
  `cargo package` has already written. Under `make boundary` the single
  `OnceLock` is what stops them; under nextest the lease is.
- **Correction, measured from the unpacked roots.** The packaged `Cargo.lock`
  is a strict subset of the workspace's at *identical* versions: comparing
  `package/<name>-0.10.0/Cargo.lock` against the repository lock gives zero
  packages by name and version that differ, only packages the packaged crate
  does not depend on. An earlier draft of this plan claimed the packaged lock
  resolved `displaydoc` 0.2.5 against 0.2.7 and `memchr` 2.7.6 against 2.8.3;
  the workspace lock holds those same versions, so that claim was wrong. The
  verify's cost is a cold *target directory*, not a different graph.

## Decision log

- 2026-11-30: **superseded by #772, and the branch's implementation dropped at
  the rebase.** #772 implemented the lever this plan named as undelivered: it
  runs both verified packaging invocations in `make boundary-prepare` and
  publishes a preparation record, so timed contracts check the record and never
  package. The lease, run guard, record, shape scan and their regressions were
  removed rather than reconciled, because carrying them would have put
  packaging back inside test processes and left the preparation record unused.
  This document is retained as the evidence record for that decision, with the
  measured result corrected to separate the eight added regression cases from
  the shared tests and to state the shared change as an aggregate rather than a
  per-test one.
- 2026-11-21: **corrected the guard-wait diagnosis** after review. An earlier
  entry named the packaging lease as the first wait a cross-process contract
  meets. `build_packaged_set` calls `hold_run` before `prepare`, so the run
  guard is the first wait and the lease is reached only once the guard is held.
  The same review found the developers' guide claiming readers "do not block
  once the roots exist", which is false for a second process; the guide now
  says a reader does not hold the *lease* while it reads, and names the guard
  wait separately.
- 2026-11-13: designed a bespoke tar/gzip reader over `tar` + `flate2`
  dev-dependencies, on scope grounds (read one archive `cargo package` just
  wrote, no re-use).
- 2026-11-14: **reversed** - deleted that unpacker entirely. The developers'
  guide forbids removing `--verify` to get past a packaging problem, and the
  nextest measurement showed the real cost is per-process repetition rather than
  `--verify` itself.
- 2026-11-14: adopted the cross-process lease instead, scoped per run via
  `NEXTEST_RUN_ID` rather than per target-directory lifetime, because the
  latter cannot cheaply prove the roots still describe the sources.
- 2026-11-14: removed a `reserve` parameter from `prepare` before it landed. It
  would have coupled "how long a wait may last" to "how long packaging takes",
  and would silently under-protect when either changed. The wait is bounded by
  the contract's own allowance instead, and an allowance spent by the wait is
  reported by the existing `Budget::bound` machinery, which names the
  invocation that could not start.
- 2026-11-14: **D3 considered and dropped.** The first candidate was the same
  mechanism `process.rs` applies to `NESTED_CARGO`: compute the packaging bound
  from what remains *after* the lease wait, rather than from a clock started
  before it. That candidate was tested against nextest's allowance and rejected
  - a wait of 878 s plus a 440 s pack is 1,318 s inside a 960 s allowance, so
  nextest would stop the test before the naming error printed. Its variant,
  letting the four `manifests::*` contracts read only invocation 1's output,
  was rejected as a weakening of "the packaged set is whole" to "the part I
  looked at is whole". The survey also found nothing to move from compile to
  metadata: the workspace contracts already resolve through `cargo metadata`.
  D3 is therefore reported undelivered rather than delivered in a form that
  trades one bound for another. No budget was raised, no test deleted or
  ignored, and the arithmetic in `boundary_packaging_test.py`
  (`PACKAGE_DEADLINE * invocations < allowance`,
  `CARGO_DEADLINE < SCENARIO_ALLOWANCE`) is unchanged.
- 2026-11-14: rejected, with reasons, three further alternatives: a larger
  `SCENARIO_ALLOWANCE` (it must stay below nextest's 960 s, and the plan's
  whole premise is that a bound smaller than the runner's is what makes a
  failure nameable); a longer-lived completion record (it cannot prove the
  roots still describe the sources); and writing the manifests straight from
  the workspace (they are the *normalized* manifests, which only
  `cargo package` produces). A fourth - warming the packaging target before the
  suite - was rejected once the timestamps showed the 802 s run was already
  warm and compiled 122 crates anyway; a warm-up only moves the same work
  earlier and is lost again on a cleaned target.
- 2026-11-14: **added the run guard** (`.boundary-run`), held exclusively by
  every process that reaches the packaging target for that process's whole
  life. Review raised a real gap: the arrival check returns `Reused` from the
  record without holding the lease, and the caller then reads roots that a
  second run's packaging step is free to replace, because the only thing
  serializing the target is a nextest test group, which is scoped to one
  invocation. Holding the lease for the consumer's reads was the suggested
  remedy and was rejected on two counts: `File::lock_shared` on a handle that
  already holds the exclusive lock is documented as unspecified and possibly
  deadlocking, so it cannot express a downgrade; and Windows has no downgrade
  at all. A checkout-wide exclusion expresses the property directly instead,
  needs no lock conversion, and is the reviewer's own second alternative. It is
  held per process rather than per call because the reads outlive `prepare` -
  which is also why it could not simply be folded into the lease. The guard
  lives in its own `run_guard` module: folding it into `lease.rs` took that
  file to 442 lines and Whitaker's `module-max-lines` refused it at 400. It
  also needs its own `no_std_fs_operations` exclusion in `dylint.toml`, on the
  same terms as the lease's, because the exclusion is keyed by module path.
- 2026-11-14: **the guard's span is a process, not a run**, recorded after
  review pointed out that it does not establish run-level exclusion. It does
  not, and the documentation now says so rather than implying otherwise: two
  whole runs can interleave process by process - A's process exits, B's
  replaces the record, A's next process packages again - which defeats
  once-per-run reuse while leaving the property the guard exists for intact.
  That property is that no packaging step can replace roots under a process
  still reading them, and a process span is exactly the span that covers those
  reads. Nothing in the suite depends on the stronger claim today; a
  run-lifetime guard keyed on `NEXTEST_RUN_ID`, or a packaging target per run,
  is the route if it ever does. The reviewer's A-B-A interleaving case is not
  written: it would need a second run identifier and a process to exit
  mid-sequence, and the behaviour it would pin is the limitation just described
  rather than a guarantee.

## Risks

- **The lease did not make the suite green on its own, and nothing on the
  branch did.** Neither the higher pass column nor the net increase of eight
  shared passes is a fix. On a contended host ten contracts still failed,
  because the shared 900 s allowance was smaller than the measured 1,144 s cold
  fill of `cargo package --verify` and smaller than the contention the suite
  ran under. That measurement is why the branch was not merged as-is; #772
  moved the fill outside every contract's allowance.
- The lease was new code on a filesystem boundary. It was mitigated by
  exempting only that module in `dylint.toml` and by regressions that pinned
  each property separately, but it is not in the merged tree: the exemption and
  the regressions were dropped with it.

## Verification plan

Historical, for the branch at `d07e7e93`:

- `make boundary` before and after, logs at
  `/tmp/boundary-before-harden-boundary-deadline-evidence-20261113.out` and
  `/tmp/boundary-after-harden-boundary-deadline-evidence-20261113.out`.
- Contention was visible in the after-run's log, and every closure assertion
  still returned a verdict.
- Gates, sequentially, each `tee`d to its own `/tmp` log: `make fmt` (only if
  Markdown changes), `make check-fmt`, `make lint`, `make typecheck`,
  `make markdownlint`, `make test-workflow-contracts`, and
  `cargo test --workspace --all-targets --all-features --no-fail-fast`.

## Outcomes and retrospective

**Delivered on the branch, dropped at the rebase.** The branch separated the
boundary suite's assertions from its wall-clock deadline with a cross-process
lease (`package_set/lease.rs`, with 8 `rstest` cases in `lease_tests.rs`), and
its deadline diagnostics named the invocation and the reason. On this loaded
host the after-run reported 42 passes where the baseline reported 26, both at
the same ~908 s wall clock; of the 44 shared tests, 34 passed and ten failed,
against 26 and 18 before. Every one of the ten residual failures named the
invocation and the bound that stopped it instead of reporting an unattributed
timeout:

- six packaging deadlines, all reading:

  ```text
  cargo package for ortho_l10n, ortho_config (bounded by the boundary
  contract's shared allowance) exceeded the 22 second deadline; its
  process tree was killed
  ```

- one consumer build cut at an 8 s remainder, in the same words;
- one `cargo metadata … waited for a sibling nested Cargo invocation to finish`;
- one negative control whose "did not behave" wraps the same blocked metadata;
- one serialization probe that timed out waiting for the lock.

The nine that are not the probe all trace to the 900 s allowance being spent
before the invocation they name could finish. In the `make boundary`
measurement the spender is the wait for `NESTED_CARGO`: one contract wins the
`OnceLock` initialization and runs the packaging step, and the rest block on
that initialization - receiving its cached `Result` afterwards, which is why
six of them print one identical 1,180-byte tail. That contract's own clock
started at `Budget::new`, so a packaging invocation bounded by what is left is
cut at the remainder. Under nextest the same arithmetic applies, but there the
spender is first the run guard: each contract is its own process, and
`build_packaged_set` calls `hold_run` before `prepare`, so a process arriving
while another holds the guard waits there and never reaches the lease. Only a
process that wins the guard goes on to `prepare`, where the lease can then be
the wait. The baseline reported the allowance as exhausted before
`cargo package` could start at all, so the lease changed the failure from
"never ran" to "ran and was cut at a named remainder", not from red to green.

**Superseded: D3 and the branch's whole functional layer.** The survey above
shows the suite already asserts every graph property from `cargo metadata`; the
only compile in the evidence path is `cargo package --verify`, whose claim *is*
the compile. Measured cost of the pair on this host is 802.0 s + 341.8 s =
1,144 s against a 900 s per-contract allowance and nextest's 960 s. Warming the
target did not reduce it: the 802 s run was already warm and still compiled 122
crates, and the 88.2 s repeat was cheap only because its immediate predecessor
had just written the fingerprints. Two candidate repairs were tested and both
failed on arithmetic or on property strength; the only remaining lever was to
move the fill outside every contract's allowance. #772 did that, with
`make boundary-prepare` and a preparation record. On rebase, the lease and the
rest of the branch's functional layer were dropped rather than run beside it.
This document is the measurement that justified #772's shape.

**Honest summary.** The branch's suite was still red on a contended host, for a
measured and named reason rather than an unattributed timeout, and no reader
should have taken its 42/10 split as green. The merged answer to that red is
the preparation step from #772, not this branch's code.
