# Migration guide: v0.12.0 to v0.13.0

## Who should read this

Read this guide before upgrading an application or library from OrthoConfig
v0.12.0 to v0.13.0. Most applications need no code changes. Library consumers
that build `cargo_orthohelp::policy` findings themselves must read section 1,
because `PolicyResult` is now `#[non_exhaustive]`.

## Impact at a glance

| Priority     | Area                        | What to do                                                      |
| ------------ | --------------------------- | --------------------------------------------------------------- |
| **Required** | Dependency versions         | Update every OrthoConfig crate requirement to v0.13.0 together. |
| **Required** | `PolicyResult` construction | Read section 1 if you build policy findings yourself.           |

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
