# Publish the Windows process adapter with v0.13.0

## Outcome and authorization

Issue #881 blocks #467 and #468. The maintainer approved a single pull request
for the extraction and release preparation on 21 December 2026. Combine the
supervision stack at #876 with the lint stack at #878. Preserve ADR 0037 and
the #762 reuse decisions. Publication itself belongs to the v0.13.0 release.

## Plan and acceptance

- [x] Check the pinned windows, WinSafe, process-wrap, rustix and fs4 APIs.
  Preserve supervised ownership, independent lease transfer, cancellation,
  readiness checks and the existing time budgets.
- [x] Move native Job Object, pipe and transfer operations behind safe APIs
  in `windows_support`. Keep `test_helpers` paths compatible. Forbid unsafe
  code in the workspace. Verify the adapter's lint table against it.
- [x] Test the portable decision and decoding paths with exhaustive finite
  cases, generated inputs, Miri and bounded verification. A completion report
  requires a signalled root and zero active members. Every list must fit the
  supplied buffer. An invalid frame must fail before duplication. Check that
  safe callers cannot forge confirmation with trybuild.
- [x] Check release ordering, rehearse a v0.13.0 bump, and verify package
  contents. Use the same `compile_time` binary in both warmups. Repeat the run
  and check dependency fingerprints for recompilation.
- [x] Run make check-fmt, make test-workflow-contracts, make typecheck,
  make lint, make markdownlint and make nixie. Run the Windows cross-check and
  hosted Windows and Linux builds before handover.
- [ ] Run local make test to completion. The shared host was saturated, so the
  hosted `build-test` jobs on Linux and Windows substitute for this local run;
  see "Evidence and decisions".

## Boundaries and recovery

Miri checks portable Rust and ownership models. Windows tests exercise the
native ABI. Model the kernel as fallible. Never treat failed observation as
exit. Do not replace teardown with unbounded waits. No proof assumes a
successful kernel call. Keep per-run logs in scratch. Restore the combined
parent tree to roll back before publication. After publication, use a new
release for repairs.

## Evidence and decisions

The pinned release helper left inline Windows dependency versions at 0.12.0 in
the first rehearsal. Inherit the versioned path from the workspace instead. The
repeated bump moved both consumers to 0.13.0 and regenerated both tracked
lockfiles. Cargo verified the resulting adapter archive. The portable Miri
suite covered rejection, ownership, membership and confirmation. Kani verified
both root states across the full count range. Native execution remains a hosted
acceptance step.

The two focused warmups ran the same compile-fail binary. The second run
retained all 28 non-empty library and metadata artefacts with unchanged
timestamps. Only the diagnostic fixture needed checking. The packaged adapter
passed Windows cross-compilation without workspace feature unification. The
full workspace passed Windows Clippy and Whitaker.

Local `make test` could not complete on the saturated shared host: seven of the
nine warmup binaries passed, and the two untouched `cargo-orthohelp` binaries
hit their command deadlines under compile admission. Hosted `build-test` jobs
on Linux and Windows run the same suite and substitute for that local run. The
Windows cross-check is `cargo clippy --target x86_64-pc-windows-msvc`.

Review found that the Windows confirmation trusted the caller-supplied
`ChildWrapper` for root exit and identity, and then that wrapper substitution
through `inner` could redirect the job. Job assignment, handle duplication and
the root identifier read now run in the spawner closure on the raw child the
spawner started, before any wrapper's `post_spawn` or `wrap_child`, and the
identifier is read from the duplicated handle with `GetProcessId`. A second
review found that an earlier `post_spawn` hook could still replace the raw
child, a later `pre_spawn` wrapper could clear `CREATE_SUSPENDED`, and a
failing earlier `post_spawn` hook dropped the bound child without killing it.
Binding therefore moved into the spawner itself; the spawner arms the owner
before the hook chain so `pre_spawn` refuses a direct `CommandWrap::spawn`
before any job or process exists, verifies the shared job slot exists before
spawning, reapplies `CREATE_SUSPENDED` after every `pre_spawn` hook
(superseding any caller `CreationFlags` wrapper), resumption refuses a thread
whose previous suspend count is zero, and a hook failure after binding
terminates the job and confirms the root exited. Regressions pass wrappers that
report another process's identifier, substitute an unrelated child through
`inner`, forge a recorded root PID with a fabricated exit, forge an exit while
the real root is alive, replace the raw child in `post_spawn`, clear creation
flags after `configure`, fail in an earlier `post_spawn`, spawn directly with a
failing hook, and resume an already-running root. A third review found that the
child wrapper still polled the inner wrapper's `try_wait` result and terminated
the job from it, so a fabricated exit could bypass the lease ordering and be
returned once the job emptied; polling now observes the retained root handle,
and a regression with a wrapper that fabricates exit while the root and its
nested member run checks both the returned status and that neither process is
terminated early. ADR 0037 carries the corresponding amendments.

A fourth review found that a spawn lease opened by the spawner still did not
prove the command belonged to the supervisor: after one configured spawn, an
unconfigured `CommandWrap` handed the same supervisor could start a process and
overwrite the retained root of the first tree. Spawns now require an
invocation-specific acknowledgement from the matching owner's `pre_spawn` hook,
consumed before any process starts, and both an unconfigured reuse and a second
spawn through the same command are refused without changing supervision state.
A regression proves the first root keeps beating after the refused spawns.
Accompanying review follow-ups recorded the ADR 0039 acceptance date and
decision, moved the Kani command into a fenced block, corrected the stale
workspace unsafe-code paragraph, separated the incomplete local `make test`
from its hosted substitute, and gave the workflow contract assertions
descriptive failure messages. A fifth review found that a re-entrant spawn from
another command's hook could borrow a configured owner's acknowledgement; the
lease is now bound to the `CommandWrap` address of the running hook chain, and
a regression proves the re-entrant spawn is refused before a job or process
exists. ADR 0037 carries the corresponding amendment.

A sixth review found that failed-spawn cleanup ran only when
`CommandWrap::spawn_with` returned `Err`, so a panicking `post_spawn` hook
unwound through `spawn_with` after binding and skipped cleanup, leaving the
bound root running when a caller caught the panic and retained the command or
supervisor. The spawner now catches an unwind around `spawn_with`, attempts
cleanup by terminating the job and confirming the root exited before resuming
the original panic payload, reports a cleanup failure through `tracing` (the
panic still resumes and termination remains unconfirmed), and a Windows
regression catches a `post_spawn` panic, retains the command and supervisor,
and proves the bound root already exited when the catch returns. ADR 0037
carries the corresponding amendment.

A seventh review accepted the unwind documentation but found the failed-hook
error-return contract still overstated cleanup: `tree::spawn` said a hook
failure after binding confirmed the bound root's exit before returning an
error, while `spawn_command` returns a combined error when terminating or
confirming the bound root fails, leaving termination unconfirmed. The public
`spawn` documentation, the spawner module and function documentation,
`docs/design.md`, `docs/developers-guide.md` and this plan now distinguish
successful cleanup (the hook error returns after the bound root's exit is
confirmed) from cleanup failure (the returned error keeps the hook error's kind
and reports both failures, and termination remains unconfirmed because job
termination may have failed or exit observation may have failed or timed out).
ADR 0037 carries the corresponding amendment.
