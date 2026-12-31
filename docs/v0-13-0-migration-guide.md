# Migration guide: v0.12.0 to v0.13.0

Windows test users keep the existing `ortho_config_test_helpers::process`
imports. Cargo resolves `ortho_config_windows_support` automatically. Mirrors
must include its v0.13.0 package before building Windows tests. Custom Windows
pipe readers must implement `AsHandle` so the adapter can borrow a live handle.
An `AsRawHandle` implementation alone no longer satisfies the reader bound.

## Who should read this

Read this guide before upgrading an application or library from OrthoConfig
v0.12.0 to v0.13.0. Most applications need no code changes. Four groups must
read further:

- Library consumers that build `cargo_orthohelp::policy` findings themselves
  must read section 1, because `PolicyResult` is now `#[non_exhaustive]`.
- Any derive carrying a struct-level `cargo_subcommand` or `cargo_bin` key must
  read section 2, because those previously ignored keys are now rejected.
- Code that names the `cargo_metadata` error type inside `cargo_orthohelp`'s
  error, or calls `run_policy_check`, must read section 3.
- Tests importing `ortho_config_test_helpers::env`,
  `ortho_config_test_helpers::cwd`, or the transitive Figment `Jail` API must
  migrate using section 4.

## Impact at a glance

| Priority     | Area                             | What to do                                                                  |
| ------------ | -------------------------------- | --------------------------------------------------------------------------- |
| **Required** | Dependency versions              | Update every OrthoConfig crate requirement to v0.13.0 together.             |
| **Required** | `PolicyResult` construction      | Read section 1 when building policy findings directly.                      |
| **Required** | Retired Cargo wrapper attributes | Read section 2 if a derive carries `cargo_subcommand` or `cargo_bin`.       |
| **Required** | `cargo_metadata` types           | Read section 3 when naming the wrapped error or calling `run_policy_check`. |
| **Required** | Test process state               | Replace the removed environment and directory guards using section 4.       |

_Table 1: Application-facing work when moving from v0.12.0 to v0.13.0._

## 1. Build policy findings with constructors

`cargo_orthohelp::policy::PolicyResult` gains a `replacement` field and becomes
`#[non_exhaustive]`, so a struct literal no longer compiles outside the crate.
Build a finding with `PolicyResult::new` and attach the optional parts with
`with_replacement` and `with_location`.

Before:

```rust
use cargo_orthohelp::policy::{PolicyResult, PolicySeverity};

let finding = PolicyResult {
    rule_id: "agent-native.example".to_owned(),
    code: "example".to_owned(),
    severity: PolicySeverity::Warn,
    message: "example message".to_owned(),
    location: None,
};
```

After:

```rust
use cargo_orthohelp::policy::{PolicyResult, PolicySeverity};

let finding = PolicyResult::new(
    "agent-native.example",
    "example",
    PolicySeverity::Warn,
    "example message",
);
```

`replacement` holds the canonical usage a finding recommends: its first
whitespace-delimited token is the canonical spelling, and any remainder
describes the value, as in `--json` or `--emoji auto|always|never`. It is
absent from the serialized report when no replacement applies, so the
policy-report schema stays version `1` and a reader that accepts unknown fields
is unaffected. A reader that rejects unknown fields may reject a report whose
findings carry `replacement`. A report written before this release still
deserializes.

Applications that read the skill-manifest validator's messages see one further
change: advice for a global `--columns`, `--terminal-width`, `--lang`, or
`--language` now names `--width <columns>` or `--locale <locale>`. No finding
appears or disappears, so no exception needs adding.

## 2. Remove the retired Cargo wrapper attributes

Design §4.17 once floated
`#[ortho_config(cargo_subcommand = "…", cargo_bin = "…")]` as a candidate
syntax for generating a Cargo external-subcommand wrapper. Roadmap item 8.3.3
evaluated it and rejected it, recording the decision in
[ADR-0038](adrs/adr-0038-reject-cargo-subcommand-wrapper-attribute.md).

The keys never generated anything: unknown struct-level keys are discarded for
forward compatibility, so the syntax compiled and did nothing until Cargo
dispatch failed at run time. They are now rejected so the failure moves to the
build:

```plaintext
error: unsupported attribute `cargo_subcommand`: OrthoConfig does not support
Cargo subcommand wrapper attributes; wrap the parser with
`ortho_config::cargo::external_subcommand`, or use the derive template in the
user's guide
```

The rejection applies to struct-level keys on `OrthoConfig` and
`RequiredConfigSchema`. The subcommand derives already rejected them. Every
other unknown struct-level key is still discarded, so no other attribute needs
changing.

To migrate, delete the two keys and keep one of the supported routes:

- the helper, `ortho_config::cargo::external_subcommand`; or
- the derive template in
  [Cargo external-subcommand entry points](users-guide.md#cargo-external-subcommand-entry-points).

If the intent was only to set a documented binary name, use the existing
struct-level `bin_name` key instead of `cargo_bin`.

## 3. Match the new cargo_metadata version

`cargo_orthohelp` now uses `cargo_metadata` 0.21 instead of 0.18, and two parts
of its public API expose that crate's types:

- The public error type wraps `cargo_metadata::Error`. Code that only displays
  or propagates the error needs no change. Code that names the wrapped type, or
  matches its variants, must depend on `cargo_metadata` 0.21.
- `cargo_orthohelp::policy::check::run_policy_check` takes a
  `&cargo_metadata::Package`. Every caller must obtain that value with
  `cargo_metadata` 0.21, even if it only propagates the returned error.

## 4. Replace process-wide test guards

Version 0.13.0 removes the `env` and `cwd` modules from
`ortho_config_test_helpers`. Imports of these modules now fail to compile. The
guards were deprecated in v0.11.0. A lock cannot keep unrelated threads from
observing changes to the test process, even if a guard restores the previous
value on drop.

OrthoConfig also stops enabling Figment's `test` feature. Tests that relied on
`ortho_config::figment::Jail` should use the same replacements below. Cargo may
still expose `Jail` if another dependency enables that feature.

| Removed API                                                         | Replacement                                                                          |
| ------------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| `env::set_var`, `env::remove_var`, `EnvVarGuard`                    | Start with a fresh `MapEnv`. Supply each value with `with_var` and omit absent keys. |
| `env::lock`, `env::with_lock`, `EnvVarLock`                         | Give each test its own environment and remove the lock.                              |
| `env::scope`, `env::scope_with`, `env::scope_from_iter`, `EnvScope` | Build one environment per case and pass it to the loader.                            |
| `cwd::set_dir`, `CwdGuard`                                          | Pin the fixture directory with `MapEnv::with_current_dir`.                           |

_Table 2: Replacements for the removed process guards._

The example uses the
[standard dependencies](users-guide.md#install-orthoconfig), including the
derive features of Clap and Serde.

For a derived configuration, pass the environment to `load_from_iter_with_env`.
This example reads port 9000 without setting `ACME_PORT` in the test process.

```rust
use ortho_config::{MapEnv, OrthoConfig, OrthoResult};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Deserialize, Serialize, OrthoConfig)]
#[ortho_config(prefix = "ACME_")]
struct Config {
    port: u16,
}

fn main() -> OrthoResult<()> {
    let environment = MapEnv::new()
        .with_current_dir("/nonexistent/acme-project")
        .with_var("ACME_PORT", "9000");
    let config = Config::load_from_iter_with_env(["acme"], Arc::new(environment))?;
    assert_eq!(config.port, 9000, "the injected environment should supply the port");
    Ok(())
}
```

For tests of a real executable, use an absolute executable path and configure
only the child. Call `Command::env_clear` to start with an empty environment,
`Command::env` to supply required values and `Command::current_dir` to select
the fixture directory. To inherit the other variables while omitting one, use
`Command::env_remove` instead of clearing the environment. Run the command with
the
[subprocess deadline helpers](users-guide.md#run-test-subprocesses-under-a-deadline).
