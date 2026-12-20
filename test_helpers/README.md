# test_helpers

Shared test-only helper utilities used by crates in the `ortho-config`
workspace.

Published package name: `ortho_config_test_helpers`.

This crate provides:

- Process supervision with bounded waits and output capture.
- Coverage support for isolated subprocesses.
- Shared text normalization functions for behavioural tests.

Version 0.13.0 removes the deprecated `env` and `cwd` guards. Inject a `MapEnv`
or configure an isolated child process. See the
[v0.13.0 migration guide](https://github.com/leynos/ortho-config/blob/main/docs/v0-13-0-migration-guide.md).

## Intended usage

This crate is intended for test targets (`[dev-dependencies]`). It is not
intended as a runtime dependency for production binaries or libraries.

## Publishing

`ortho_config` and other workspace crates depend on this crate as a versioned
dependency during `cargo publish` verification. Publish
`ortho_config_test_helpers` before publishing crates that rely on it.
