# Architectural decision record (ADR) 0037: Tie nested build lifetimes to the supervising helper

## Status

Accepted.

Date: 2026-12-01.

This record amends the "Descendants of an interrupted helper" subsection of
[ADR-0014](adr-0014-documentation-build-ownership.md).

## Context and problem statement

The identifier-artefact fixture leases a private Cargo target and hands each
nested Cargo invocation a duplicate of the lease handle as its standard input.
That keeps the target refused for as long as Cargo lives. Cargo gives its own
children — build scripts and rustc — a null standard input, so they never
receive the handle. Once Cargo exits, those descendants can still be writing
while the inherited lease has been released, and a replacement test process can
acquire the target and run `cargo clean -p orthohelp_fixture` underneath them.

The test runner gives every child its own process group (Unix) or Job Object
(Windows). That is what lets the runner kill a whole build at its deadline, but
it also means the parent test's kill of the helper reaches the helper alone. On
Unix the nested Cargo build is in a different group, so it survives its
supervisor. Killing only the helper therefore leaves Cargo and its descendants
running; the helper's own lease handle has closed, and Cargo's duplicate is the
only thing still refusing the target. When Cargo then exits, the target becomes
acquirable while a build script or rustc may still be writing. This is the
shared-target race the lease exists to prevent, reached through a failure path.

Review of PR #664 argued that the parent's kill could only land in the last 60
seconds of the helper's own envelope. That bound is not established. The
scenario envelope starts before the lease wait, while the parent starts its
deadline only after releasing its own lease, so the two clocks do not coincide.
A parent error can also drop the helper before either envelope is spent, and an
expired `await_exit` is reachable while the helper is inside a nested build or
its reader cleanup. A killed helper cannot enforce Cargo's own deadline either:
nothing signals the nested Cargo group, so work outlives the bound that was
supposed to contain it.

## Decision drivers

- Teardown of a helper must terminate the build it supervises before the
  target lease can be reacquired.
- The runner's own deadline kill must remain independent of the helper: a
  nested Cargo that outlives its bound still takes its whole tree with it
  without waiting for the helper to die first.
- The mechanism must work on the workspace's supported test platforms, Unix
  and Windows, without weakening the existing supervision of the runner's
  direct child.
- A teardown that cannot confirm completion must fail loudly rather than
  report a clean tree.
- The change belongs in shared process-runner infrastructure, not in the lease
  or in one regression's harness.

## Requirements

### Functional requirements

- A helper's supervisor-tree teardown terminates the helper's group and every
  distinct nested process group in its boundary, or the helper's job and every
  nested job in its hierarchy. The boundary is the helper's dedicated session
  when the helper was spawned as a session leader.
- Teardown confirms that no recorded group still has a live member before it
  reports success.
- A teardown that cannot confirm completion leaves a live helper stopped or
  suspended so its inherited lease stays held; it must not release the lease
  while an unconfirmed descendant might still be writing. A root that exited
  before enumeration is reported as unconfirmed after its group is signalled
  and it is reaped, and a root already reaped before the freeze is refused
  without a signal.
- Teardown refuses to signal after the root has been reaped, because the
  process-group identifier may then name an unrelated group.
- The per-tree deadline kill keeps its existing behaviour for the runner's
  direct child.
- A regression kills the helper mid-build and proves no process is still
  writing to the target before a new leaseholder acquires it.
- A second regression proves the runner's own deadline kill still removes the
  build tree while the helper is alive.

### Technical requirements

- Unix teardown is available only where non-reaping root observation exists:
  Linux, Android, FreeBSD, Haiku, and macOS. Other Unix targets report
  `Unsupported` rather than observing the root by reaping it.
- Linux reads parent, process group, session, and state from
  `/proc/<pid>/stat`; other supported Unix targets take a
  `ps -A -o pid=,ppid=,pgid=,stat=` snapshot while the supervisor is frozen.
  Session membership there is queried per process with `getsid`, because macOS's
  `ps` has no numeric session-ID keyword.
- A supervisor that needs the stronger boundary is spawned as a session leader
  with `setsid`. Teardown scans that dedicated session, so a writer whose own
  parent exited and re-parented it remains reachable. A descendant that calls
  `setsid` leaves the boundary and is recorded as a limitation.
- Teardown never signals the caller's group, group 0, or group 1, and refuses
  to scan a session that is the caller's own.
- Unix enumeration freezes each newly discovered group and any recorded group
  with a running member, including the supervisor's group, and repeats until a
  pass taken after every recorded member is stopped adds no group.
- Windows teardown suspends the root's threads repeatedly until a fresh
  snapshot finds no unsuspended thread, terminates the job's other processes,
  confirms the job's process list names only the root, then terminates the job
  and polls `QueryInformationJobObject` until the aggregated `ActiveProcesses`
  count reaches zero **and** the wrapped root returns an exit status; an empty
  count alone can precede the root handle signalling. Each enumerated thread is
  opened once with query, suspension, and context-read rights, its owner is
  verified with `GetProcessIdOfThread`, and the same retained handle supplies
  its creation time, the suspension, and the confirmation, so a reused thread
  ID cannot reach another process. A suspension request is confirmed by reading
  the suspended thread's control context through `GetThreadContext` with a
  `CONTEXT` buffer aligned to the 16 bytes the SDK requires; a failed read
  resumes the thread and is reported rather than assumed suspended. A thread
  already at the maximum count is reported. A pass that skipped an entry always
  takes another snapshot before suspension is considered complete. Completion
  ports are deliberately unused because their notifications are not guaranteed.
  A nested job may already be terminating a member asynchronously; the member
  pass checks both successful and access-denied `TerminateProcess` requests
  against the retained member handle, and only a signalled handle within the
  original deadline confirms the exit, so a denied request is never mistaken
  for an exited member.
- Neither the outer job nor any nested job sets `JOB_OBJECT_LIMIT_BREAKAWAY_OK`
  or `JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK`, and spawning passes no
  `CREATE_BREAKAWAY_FROM_JOB` flag.
- Both mechanisms are bounded by the caller's teardown budget and report
  survivors, a non-zero active count, or an unconfirmed root exit instead of
  claiming success.

## Options considered

### Option A: Supervisor-tree teardown from the supervising process

The parent that owns the helper records the helper's groups, kills nested
groups before the helper's own group, and confirms that the recorded groups are
empty. On Windows the outer Job Object already contains the nested job, so
terminating it and polling the aggregated accounting is the same decision.
Accepted.

### Option B: `PR_SET_PDEATHSIG` on the nested child

Rejected. The signal is Linux-only and would need an `unsafe` `pre_exec`. It is
also per-process: it would have to be set on Cargo, and Cargo's own children —
build scripts and rustc — would not inherit it, so it cannot remove the whole
tree. It also ties the build to the helper's death rather than preserving the
runner's own, earlier deadline kill.

### Option C: Put the nested build in the helper's process group

Rejected. The helper's runner kills its child's group at the deadline. If Cargo
shared the helper's group, that kill would signal the helper itself, and a
shared group cannot be arranged before the helper has been spawned into its own
group. A *dedicated* session is different: the helper is a session leader, and
the nested build keeps its own process group inside that session, so the
runner's group kill still reaches only that build.

### Option D: Rely on escaped groups or sessions

Rejected as the primary mechanism. A descendant that calls `setpgid` or
`setsid` leaves the enumerated groups, so teardown cannot promise to reach it.
The lease still protects the target while every inherited handle is open, and
teardown reports survivors it can observe. Escaped descendants are recorded as
a known limitation rather than silently treated as covered.

### Option E: Depend only on parent-link scans

Rejected for the lease helper. A Cargo that exits before teardown observes it
re-parents its build script, so a scan from the helper root no longer finds the
writer. The helper therefore leads a dedicated session and teardown scans the
session; parent-link scans remain for callers that do not need that boundary.

*Table 1: Comparison of teardown mechanisms.*

| Topic                    | Supervisor tree  | Dedicated session | PDEATHSIG  | Shared group     |
| ------------------------ | ---------------- | ----------------- | ---------- | ---------------- |
| Reaches Cargo's children | Yes              | Yes               | No         | Yes              |
| Reaches re-parented work | No               | Yes               | No         | Yes              |
| Preserves deadline kill  | Yes              | Yes               | Yes        | No               |
| Platform coverage        | Unix and Windows | Unix              | Linux only | Unix and Windows |
| Needs `unsafe`           | Only Windows API | `setsid` wrapper  | Yes        | No               |
| Confirms empty tree      | Yes              | Yes               | No         | No               |

## Decision outcome / proposed direction

`test_helpers::process::tree::configure` and `configure_session` both return a
`Supervisor` handle that records the spawned root and, on Windows, a duplicate
of the owned job handle. `configure_session` also makes the root a session
leader. Both platforms reject a child whose identifier is not the recorded
root, and a configured command refuses a second spawn so that root cannot be
overwritten. The handle's `terminate` operation performs a confirmed teardown:

- **Unix.** Refuse if the root was reaped. Send `SIGSTOP` to the supervisor's
  group. A session-isolated supervisor then scans its dedicated session; a
  parent-link supervisor scans the root's descendants. In either case, repeat
  the scan: `SIGSTOP` every newly discovered group, re-freeze any recorded
  group with a running member (including the supervisor's group, because a
  member forked before the first stop can call `setpgid` after a nested scan),
  and rescan until a pass taken after every recorded member is stopped adds no
  group. `SIGKILL` the recorded groups before the supervisor's own group, and
  poll them until no non-zombie member remains. A failed scan, a group that
  will not stop, or a surviving group returns with the supervisor still
  stopped; its inherited lease therefore stays held. A root that exited before
  enumeration has its group signalled and is reaped, then teardown reports that
  state rather than treating it as clean, because its children were re-parented
  when it exited. A root already reaped before the freeze is refused without a
  signal, because its identifier may name another group.
- **Windows.** Suspend the root's threads until a fresh snapshot finds no
  unsuspended thread, terminate every other process the job's process list
  exposes, then terminate the job and poll until `ActiveProcesses` reaches zero
  and the wrapped root has exited. A thread created after an earlier snapshot
  is seen by the next round and suspended; only a round with no new thread ends
  the suspension. Each suspension is confirmed by reading the stopped thread's
  control context through `GetThreadContext`, using a `CONTEXT` buffer
  over-aligned to the 16 bytes the API requires because the generated binding
  carries only the alignment of its widest field. Microsoft documents that
  terminating a nested job hierarchy starts with the child job at the bottom,
  so the root's own job entry is terminated after the nested build's processes;
  the fully suspended root keeps its inherited lease until that point. The
  manual descendant pass is a best-effort drain where the process list exposes
  nested members, and the final job termination covers any child that appeared
  after the last list. A nested job may already be terminating a member
  asynchronously; the member pass checks both successful and access-denied
  `TerminateProcess` requests against the retained member handle and confirms
  exit only when that handle signals within the original deadline, because a
  denied request alone proves nothing. A failure during suspension leaves the
  root partially or fully suspended; the parent never terminates a root it
  could not suspend, so the inherited lease stays held while the helper lives.
  A thread that remains unsuspended can still exit the helper itself, and no
  user-mode API prevents that. The helper keeps a job handle alive so
  `KILL_ON_JOB_CLOSE` does not release the lease until the process exits.
  Nested assignment is available from Windows 8; on older hosts
  `AssignProcessToJobObject` fails and the spawn fails closed.

The identifier-artefact helper is spawned through the session-isolating
wrapper. Its `await_exit` expiry and `Drop` both run the teardown before
returning or unwinding; a failed attempt remains retryable, so `Drop` makes one
recovery attempt.

The lease-handoff regression also holds the lease in the parent: the parent
acquires it, passes a duplicate as the helper's standard input, and releases
its own handle only after a confirmed teardown. The helper adopts that handle
instead of acquiring its own and passes the same handle to Cargo. The helper
retains a job handle past a failed drop, and the parent retains its own lease
past an unconfirmed teardown, so the target stays refused even if the helper
and Cargo both exit before a writer stops. The regression also confirms the
writer is inactive and the heartbeat is unchanged before the parent releases
its handle. This does not cover abrupt death of the parent itself. A confirmed
teardown is attached to the timeout error so a regression can assert it; an
unconfirmed one is marked through the runner's cleanup-incomplete convention.
When the recovery attempt also fails, the helper keeps a job handle alive past
its own drop, so the suspended Windows root's lease is held until the process
exits. The helper's own `kill_alone` still signals only its own group (Unix) or
job (Windows), which the interruption tests rely on.

The runner's per-tree kill is unchanged. On Unix the runner still kills the
group of the direct child it started; on Windows it still terminates that
child's job. This decision adds a second operation for a supervisor's whole
tree; it does not replace the deadline path.

## Goals and non-goals

- Goals:
  - Close the failure-path race between a helper's death and the target
    lease becoming acquirable again.
  - Confirm teardown instead of inferring it from a single signal.
  - Keep the runner's deadline kill independent and working.
- Non-goals:
  - Tying production supervisors, such as the documentation bridge build, to
    their own death. That remains the existing cleanup-marker contract.
  - Reaching a descendant that deliberately escapes its process group or
    session.
  - Reclaiming the bridge-build marker automatically. The precondition for
    safe reclamation — production supervisor death terminating the tree — is
    not met by this record, so the marker stays fail-closed.

## Migration plan

1. Add the `Supervisor` handle and confirmed teardown to the shared Unix and
   Windows tree wrappers, including a session-isolating Unix wrapper, leaving
   the wrapper's existing kill untouched.
2. Move the identifier-artefact helper onto the session-isolating wrapper and
   run teardown from `await_exit` expiry and `Drop`.
3. Add real-Cargo regressions for lease handoff and for the independent
   runner deadline, gated to Windows and to Unix targets with non-reaping root
   observation.
4. Record the Windows and Unix mechanisms, the rejected options, and the
   remaining limitations in this ADR and amend ADR-0014.

## Known risks and limitations

- A session-isolated helper keeps a re-parented writer reachable because the
  writer remains in the helper's session. A caller that uses the parent-link
  `configure` instead, or a descendant that calls `setsid`, leaves that
  boundary; teardown then reports only what it observed. The inherited lease
  protects the target only while a holder remains: a build script or `rustc`
  that escapes enumeration never inherited the handle, so the target can become
  acquirable while it still writes.
- Windows terminates child jobs before the parent job's processes, but
  `TerminateProcess` is asynchronous: a terminated child can still have kernel
  I/O in flight when the root's lease closes. No user-mode API confirms that
  I/O has completed. Suspending the root and draining the job's process list
  before the final job termination is the strongest ordering the platform
  exposes; the ADR does not claim that pending kernel I/O is quiescent.
- A root that exited before enumeration has already re-parented its children.
  Teardown signals its group, reaps it, and reports that state as unconfirmed
  rather than pretending it stopped the tree. A failed Unix teardown after the
  freeze leaves the root stopped and holding its lease; the caller must
  terminate it explicitly. A failed Windows teardown leaves the root suspended
  and the helper keeps a job handle alive until the process exits, so
  `KILL_ON_JOB_CLOSE` cannot release the lease early. Recovery must not assume
  every failed teardown leaves a stopped root.
- An abrupt death of the supervising *test* process, without `Drop` running,
  leaves no agent to perform teardown. No kernel tie is established here.
- A descendant that calls `setsid` leaves the session, and one that changes
  group in a parent-link-only scan can leave the enumerated set. The lease
  helper uses the session boundary, where a `setpgid` within the session
  remains covered.
- A child forked during the supervisor-group `SIGSTOP` can call `setpgid`
  after the final scan and leave the recorded group set; the stability check
  re-freezes observed running supervisor-group members before reporting
  stability, which narrows but cannot close this race without a ptrace-style
  freeze. The session boundary still covers a `setpgid` that remains in the
  session, and the inherited lease protects the target only while a holder
  remains.
- A helper that exits unsuccessfully can be reaped before the parent's
  backstop runs. Its descendants then have no lease holder; the parent reports
  the unconfirmed tree by root identifier and stable failure category rather
  than claiming success. The nested runner's own group kill runs before the
  helper exits. Recovery for a stopped Unix root, including the ownership and
  writer-liveness checks it requires, is documented in the developers' guide.
- Windows hosts before Windows 8 cannot nest jobs, so the helper's spawn fails
  closed rather than running an unowned tree.
- The bridge-build cleanup marker remains fail-closed because a production
  supervisor's death still does not terminate the tree it started.

## Verification

The pure parts of the scan carry property tests in `test_helpers`:

- The freeze step (`freeze_new_groups`) is a set difference over observed
  groups. A property asserts that repeated freezing only grows the set, reaches
  a fixed point, and never freezes a group twice.
- The `ps` row parser is property-tested over generated valid rows and rows
  with missing fields: valid rows round-trip each field, and incomplete rows
  are ignored.
- The parent-link walk is property-tested against an independent
  ancestor-chain model over generated forests: the walked set is exactly the
  nodes whose parent chain reaches the root, and it never contains the root or
  one of its ancestors.

Linux thread-group aggregation also has a hosted Linux regression: a Python
process whose main thread calls `pthread_exit` while a worker sleeps leaves a
zombie leader, the folded state stays running, and teardown confirms the tree.
The fold's running, stopped, and dead cases have unit tests against a temporary
`/proc`-shaped directory; a vanished task directory is reported as an error
rather than a confirmed death. The `ps` classifier tests compile in Linux test
builds and run on the hosted Linux leg; the `ps` execution helpers remain
non-Linux-only, so their platform integration is not exercised by hosted CI.

The remaining invariants are covered only by real-process probes because they
depend on kernel state or Windows handles: freeze convergence against running
descendants, a member that forks and calls `setpgid` into a new group before
stability, survivor confirmation after `SIGKILL`, Windows suspension
confirmation through `GetThreadContext`, and job drain. The Windows suite also
terminates a running nested-probe tree and asserts the confirmed empty job. No
bounded-model or deductive proof is claimed; the properties above are samples
over their stated generators, not a proof for all inputs.

## Architectural rationale

Ownership belongs with the process that can observe and confirm it. The runner
already owns each child's tree for its deadline; the new supervisor handle
extends that ownership to the tree a helper's own runner created, without
collapsing the two. Both platforms express the same decision — terminate the
hierarchy, then observe it empty — through the mechanism each provides. The
teardown is shared infrastructure so the lease, the regressions, and future
supervised helpers all use one implementation rather than one `ps` snapshot per
call site.

## Amendments

### 2026-12-31: trusted root observation on Windows

The Windows confirmation observes root exit on a process handle the supervisor
retains at spawn, duplicated from the suspended child before it is resumed or
reaped, rather than on the `try_wait` result of the caller-supplied
`ChildWrapper`. The pinned `process-wrap` trait lets a safe implementation
override `id` and `try_wait`, so a wrapper could report the recorded root PID
and a fabricated exit while the real root had not signalled. The original
decision's joint requirement stands: confirmation still needs both a signalled
root and an aggregated active count of zero. The change is the source of the
root observation. The recorded root identifier is likewise read from that
retained handle with `GetProcessId`, so a wrapper that overrides `id` cannot
misdirect thread resumption or teardown at another process. Job assignment,
handle duplication and the identifier read run in the `post_spawn` hook, which
receives the child the spawner returned before any wrapper's `wrap_child`, so
an earlier wrapper cannot substitute another process through
`ChildWrapper::inner`.

### 2027-01-01: bind the Windows root in the spawner closure

The 2026-12-31 amendment's `post_spawn` hook does not close two gaps in the
pinned `process-wrap` hook order. Every `post_spawn` hook runs with
`&mut std::process::Child`, so an earlier safe wrapper can replace the raw
child before the job binds it; and every `pre_spawn` hook runs before the
spawner, so a later `CreationFlags` wrapper can replace the `CREATE_SUSPENDED`
flag that `pre_spawn` set. A later failing `post_spawn` hook also dropped the
raw child without killing it. Job assignment, handle duplication, the
`GetProcessId` read, and thread resumption now run inside the spawner closure
passed to `CommandWrap::spawn_with`, after all `pre_spawn` hooks and before any
`post_spawn` or `wrap_child` hook. The spawner arms the owner before the hook
chain runs, so the owner's `pre_spawn` refuses a direct `CommandWrap::spawn`
before a job is created or a suspended root starts; since `process-wrap`
returns before `wrap_child` when a `post_spawn` hook fails, refusing there
would otherwise strand a root outside the job. The spawner then verifies that
the owner's `pre_spawn` created the job in its supervisor's shared slot before
spawning, so a command configured with another supervisor is refused without
starting a process. It reapplies `CREATE_SUSPENDED` alone after every
`pre_spawn` hook, superseding any caller `CreationFlags` wrapper:
`process-wrap` 9.1.1's `CommandWrap::get_wrap` downcasts the boxed trait object
rather than the wrapper and panics when the wrapper is present, so wrapper
state cannot be read back. Resumption refuses a root thread whose previous
suspend count is zero. `spawn` is the public entry point that pairs the command
with the supervisor that configured it. If a hook fails after binding, the job
is terminated and the retained root handle and aggregated count are observed
before the error returns. All previously stated confirmation and identity
requirements stand; only the hook that performs binding changed.

### 2027-01-01: poll exit on the retained root handle on Windows

The child wrapper returned by the configured spawner no longer treats a
caller-supplied inner `ChildWrapper::try_wait` result as root exit or as the
reported status. A wrapper registered before `configure` can return a
fabricated exit status while the real root is alive; polling the returned child
would then terminate the Job Object without first suspending the root and
draining its descendants, bypassing the lease ordering above, and would later
report the fabricated status once the job emptied. Polling now observes the
same retained root handle that `Supervisor::terminate` already uses: a
fabricated result neither terminates remaining members nor completes the tree,
and the status returned after root exit is read from that handle with
`GetExitCodeProcess` only after a zero-timeout wait confirms exit. The inner
wrapper is still retained for stream access and delegation of the other
`ChildWrapper` methods, and the job's aggregated active-process count still has
to reach zero before the tree completes. Previously stated confirmation and
identity requirements stand.

### 2027-01-01: require an invocation acknowledgement for Windows spawns

Opening a spawn lease is not by itself proof that the command about to spawn
was configured by the supervisor running it. After one successful configured
spawn through a supervisor, a second unconfigured `CommandWrap` handed that
same supervisor has no owner hook to refuse it; it could pass the shared job
slot check, start a process, and overwrite the retained root of the first tree.
The supervisor and its configured owner now share a `SpawnLease` whose
invocation token changes on every spawn. The spawner opens a fresh invocation
before the `process-wrap` hook chain runs, binding it to the address of the
`CommandWrap` being spawned, and the owner acknowledges that exact token from
`pre_spawn` only after creating its job and confirming that neither the job
slot nor the root slot is already occupied. Because `pre_spawn` receives the
`CommandWrap` whose hook chain is running, a re-entrant spawn that calls
`spawn_with` on a configured command from inside another command's hook cannot
lend that command's acknowledgement: its hook chain carries a different
`CommandWrap` address and is refused. The spawner consumes the acknowledgement
before starting a process and refuses an unacknowledged invocation with
`InvalidInput` without touching supervision state. The invocation guard returns
the lease to idle on every exit path, including a hook that unwinds, and a
supervisor refuses a concurrent spawn while its lease is open. Previously
stated confirmation and identity requirements stand; only the proof that the
owner prepared the current spawn changed.

### 2027-01-02: clean up the Windows bound root after an unwinding hook

The 2026-12-31 amendment's failed-spawn cleanup runs only when
`CommandWrap::spawn_with` returns `Err`. In the pinned `process-wrap`, a
`post_spawn` or `wrap_child` hook runs after the spawner returns, and a
panicking hook unwinds through `spawn_with` instead of returning an error. The
spawner had already bound and resumed the root, so a caller that caught the
panic and retained the command wrapper or supervisor would leave the root
running until it exited or the last Job Object owner dropped. The spawner now
catches an unwind around `spawn_with`: when the root was bound, it attempts
cleanup by terminating the job and confirming the root exited before resuming
the original panic payload unchanged. A cleanup failure on the unwind path is
reported through `tracing` because the panic resume cannot return an error, and
the payload still resumes, leaving termination unconfirmed. A Windows
regression registers a `post_spawn` hook that panics, catches the resumed
panic, retains the command wrapper and supervisor, and proves the recorded
bound root already exited when the catch returns, before the owners are
dropped. Previously stated confirmation and identity requirements stand; only
cleanup after a hook that unwinds changed.

### 2027-01-02: confirm the failed-hook error contract

The 2026-12-31 amendment states that a hook that fails after binding has the
job terminated and the retained root handle and aggregated count observed
before the error returns. That held on the successful path only:
`spawn_command` returns a combined error when terminating the job or confirming
the root exited fails, and termination then remains unconfirmed. The public
`spawn` documentation, the spawner module and function documentation, the
design and developers' guides and the ExecPlan now distinguish the two
outcomes. On successful cleanup the hook failure is returned after the bound
root's exit is confirmed. On cleanup failure the returned error keeps the hook
error's kind and reports both the hook failure and the cleanup failure;
termination remains unconfirmed because job termination may have failed or exit
observation may have failed or timed out. On the unwind route, cleanup failure
is reported through `tracing` and the panic still resumes, as the previous
amendment records. Previously stated confirmation and identity requirements
stand; only the documentation of the failed-hook error contract changed.
