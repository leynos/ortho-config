# Architectural decision record (ADR) 0031: Treat Cargo configuration as a documented trust boundary for the release helper

## Status

Accepted.

Date: 2026-12-01.

## Context and problem statement

Issue #438 found that `scripts/bump_version.py` expanded `workspace.members`
with `Path.glob`, followed directory symlinks, and rewrote every match, so a
malicious checkout could rewrite an adjacent manifest when a maintainer ran the
documented release helper. The fix delegates the whole-workspace bump to the
pinned Lading revision that implements the confinement preflight (Lading pull
request 411): patterns are validated lexically, every component is inspected
with `lstat`, canonical containment is proved, non-regular targets are
rejected, and the complete write plan is computed before the first mutation.

Review then raised a separate question. The preflight governs the paths a bump
may write; it does not govern Cargo. Lading's lockfile step runs
`cargo metadata` and `cargo update` from the workspace root, and Cargo merges
configuration from every source it can see:

- environment variables, including `CARGO_*`, `RUSTC_WRAPPER`, and `RUSTDOC`;
- the nearest `.cargo/config.toml` walking up from the working directory
  through every ancestor;
- the same files under `$CARGO_HOME`;
- `/etc/cargo/config.toml` on Unix;
- every file named by an `include` key, which takes a list of paths relative to
  the including file and ranks below it.

A legacy `.cargo/config` outranks `config.toml` in the same directory. Any of
these sources can replace a registry under `[source]` or set
`credential-process` and `cargo:token-from-stdout`, which run an arbitrary
command as the maintainer. A planted configuration therefore defeats the path
preflight: it executes code at release time without touching a confined write
target.

The question is where that risk is owned. Every `cargo` invocation in this
repository already trusts the checkout and its environment, including
`make test`, `make publish-check`, and the build-limited compiler wrappers. The
release helper adds no new isolation, and cannot add it without changing which
configuration the lockfile is resolved under.

## Decision drivers

- Keep the lockfile a real release produces identical to the one the
  repository's own gates resolve; a helper that ignored the workspace's
  configuration would generate a lockfile no other command had seen.
- Do not imply isolation the helper does not provide.
- Keep the release path in the component that owns multi-crate workspace
  releases. Lading invokes Cargo and owns lockfile planning and regeneration.
- Give maintainers a concrete, complete checklist rather than a vague warning.
- Keep the accepted risk reviewable, so a later isolation feature can replace
  it deliberately.

## Requirements

### Functional requirements

- State every Cargo configuration source that can affect a bump.
- State plainly that the confinement preflight does not sandbox Cargo.
- Give the maintainer a way to inspect the merged configuration.
- Record the residual risk and the direction for closing it.

### Technical requirements

- Change no runtime behaviour in this repository; the decision is about
  documentation and ownership.
- Remain accurate for the pinned nightly toolchain, not just a stable release.
- Reference the upstream issue that owns any future isolation.

## Options considered

### Option A: Accept and document the boundary

Record that the release helper trusts the checkout and environment exactly as
any `cargo` command does, enumerate every effective source, and point at
`cargo -Z unstable-options config get` as the inspection step. No code change.

### Option B: Sandbox Cargo inside the wrapper

Run Lading with a neutral configuration root, an isolated `CARGO_HOME`, and a
scrubbed environment. Rejected. The workspace's own `.cargo/config.toml` is
part of the build standard, and a legitimate release may depend on source
replacement or credentials configured in `CARGO_HOME` or an ancestor. Ignoring
them would resolve a different dependency graph from the one the gates tested,
which is worse than the risk it removes. The wrapper also cannot isolate a
process Lading starts; the boundary belongs in Lading.

### Option C: Refuse when any external configuration exists

Fail the bump when a configuration file is discovered outside the workspace
root. Rejected. A `CARGO_HOME` configuration is normal, and the repository's own
`/etc` or ancestor configuration may be required; refusing by default would
break every legitimate run for a check the caller cannot easily satisfy.

### Option D: Confine Cargo in Lading

Add a strict mode or a fail-closed preflight to `lading bump`, where the Cargo
invocations live. Accepted as the direction for the defect, tracked upstream;
not implemented in this repository.

| Topic                        | A: document | B: wrapper sandbox | C: refuse external | D: confine in Lading |
| ---------------------------- | ----------- | ------------------ | ------------------ | -------------------- |
| Lockfile matches the gates   | Yes         | No                 | Yes                | Yes                  |
| Removes the execution risk   | No          | Partly             | Partly             | Yes                  |
| Works with legitimate config | Yes         | No                 | No                 | Yes                  |
| Owned by the Cargo invoker   | No          | No                 | No                 | Yes                  |
| Needs a runtime change here  | No          | Yes                | Yes                | No                   |

_Table 1: Comparison of Cargo trust-boundary options._

## Decision outcome / proposed direction

Adopt Option A in this repository and pursue Option D upstream.

The release helper is documented as trusting the checkout and environment in
the same way as every other `cargo` command: only run it in a tree and
environment whose Cargo configuration you have reviewed. The developers' guide
enumerates each effective source, including `include` files and the legacy
`config` precedence, and names `cargo -Z unstable-options config get` as the
inspection step. The guide also states that `build-limits` admission and other
wrappers are inherited the same way and are not sandboxed.

The defect itself is filed as [lading#438][lading-issue]. Lading owns the Cargo
invocations, so a strict mode, a fail-closed preflight, or at minimum a
provenance report belongs there. When that lands, this ADR is superseded and
the helper gains the isolation without the wrapper reimplementing it.

## Goals and non-goals

- Goals:
  - Record the accepted residual risk and who owns it.
  - Give maintainers a complete list of Cargo sources to review.
  - Keep the lockfile consistent with the repository's own gates.
- Non-goals:
  - Isolate Cargo inside `scripts/bump_version.py`.
  - Reimplement Lading's lockfile behaviour in this repository.
  - Change the confinement preflight for write targets.

## Migration plan

The decision changes documentation only, so there is no migration for
consumers. The release procedure gains one review step: inspect the merged
Cargo configuration before a live bump. When Lading ships confinement, the
guide's checklist is replaced by the new flag or failure mode and this ADR is
superseded.

## Known risks and limitations

- Residual risk is accepted: a maintainer who runs the helper in an untrusted
  tree can still have a planted Cargo configuration execute as themselves.
- The checklist depends on the maintainer actually following it; it is not
  enforced by code.
- The enumeration is tied to Cargo's discovery rules. A future Cargo version
  that adds a source would need this ADR and the guide updated.
- `cargo config get` is unstable and requires `-Z unstable-options` on the
  pinned nightly, so the inspection step is tied to that toolchain.
- The upstream issue may not be actioned promptly; the boundary remains until
  it is.

## Architectural rationale

The confinement preflight is domain policy over write targets, and it belongs
beside the write plan in Lading. Cargo configuration is ambient process state,
owned by whichever process invokes Cargo. Mixing the two would either give the
wrapper a second Cargo policy to maintain or produce a lockfile that disagrees
with every other command in the repository. Keeping the accepted risk explicit
in an ADR preserves the reasoning for the next maintainer and makes the
upstream fix the natural way to retire it.

## References

- [Issue #438: Confine `bump_version` workspace-member rewrites][ortho-issue].
- [PR #787: Confine bump_version workspace member rewrites][ortho-pr].
- [lading#438: bump: confine the Cargo configuration a release may load][lading-issue].
- [Lading PR #411: Confine all bump write targets][lading-pr].
- [Developers' guide: releasing the workspace](../developers-guide.md).

[ortho-issue]: https://github.com/leynos/ortho-config/issues/438
[ortho-pr]: https://github.com/leynos/ortho-config/pull/787
[lading-issue]: https://github.com/leynos/lading/issues/438
[lading-pr]: https://github.com/leynos/lading/pull/411
