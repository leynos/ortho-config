# Architectural decision record (ADR) 0039: Isolate Windows supervision

## Status

Accepted for v0.13.0 on 2026-12-21. Publish the Windows process-supervision
adapter as a separate crate, `ortho_config_windows_support`, ahead of its
consumers, keeping `process-wrap` and WinSafe inside it while the workspace
forbids unsafe code.

## Date

2026-12-21.

## Context and problem statement

[ADR 0037](adr-0037-tie-nested-build-lifetimes-to-the-supervising-helper.md)
requires a parent-held lease and confirmed process-tree teardown. The workspace
must forbid unsafe code while retaining these guarantees on Windows.
[Issue 881](https://github.com/leynos/ortho-config/issues/881) blocks the lint
adoption in issues 467 and 468.

## Decision

Publish `ortho_config_windows_support` before its consumers. Keep
`process-wrap` for command composition and WinSafe for liveness probes. The
adapter uses the existing Windows bindings for job ownership, suspended
startup, thread identity and context, pipe observation, and lease duplication.
A liveness probe alone cannot confirm that a nested job has drained.

The workspace forbids unsafe code. Only the adapter copies the workspace lint
table and changes `unsafe_code` to `deny`. Each native operation needs an
item-scoped expectation and a documented safety argument. A workflow contract
compares every lint. A module-level exemption in the helpers would leave
unrelated test support able to relax the policy.

The shared helpers retain their supervision paths and own deadlines, output
budgets and cancellation policy. The documentation runner owns the lease
protocol. It supplies a private pipe and a borrowed child. Only the kernel
resolves the child-local number. Reject malformed frames before duplication and
drop a non-disk duplicate immediately. A successful transfer does not establish
the identity of a file supplied by an untrusted peer. This protocol is confined
to the cooperating helper.

## Consequences

Release tooling must handle Windows dependencies even on Linux. Miri checks
portable ownership and validation. Kani checks the two observations needed for
confirmation. Native Windows tests exercise the ABI, suspension failures,
nested jobs, pipe closure and lease handover. Revisit the native calls when the
approved libraries provide equivalent ownership and failure semantics.
