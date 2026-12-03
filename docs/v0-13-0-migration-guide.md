# Migration guide from v0.12.0 to v0.13.0

Start by updating the OrthoConfig dependencies. An application that derives its
configuration and handles load errors generically can usually stop there. Two
changes need attention: code that builds a `cargo_orthohelp` policy finding by
struct literal now builds it through constructors, and the skill-manifest
validator gives different vocabulary advice.

| If the application…                            | Review this change                                                                |
| ---------------------------------------------- | --------------------------------------------------------------------------------- |
| Builds `cargo_orthohelp::policy::PolicyResult` | [Build findings through constructors](#build-findings-through-constructors)       |
| Relies on skill-manifest vocabulary advice     | [Review the corrected vocabulary advice](#review-the-corrected-vocabulary-advice) |

_Table 1: Application-facing work when moving from v0.12.0 to v0.13.0._

## Update dependency versions

Update the runtime crate, and any direct macro or tooling dependency, as one
unit.

Before:

```toml
[dependencies]
ortho_config = { version = "0.12.0" }
```

After:

```toml
[dependencies]
ortho_config = { version = "0.13.0" }
```

Every `ortho_config` crate shares one version, so a workspace updates the
runtime crate, the macro crate, and `cargo-orthohelp` together. The crates are
pre-1.0, so released minor versions may contain breaking changes; this guide
calls out the ones an application can encounter.

## Build findings through constructors

`cargo_orthohelp::policy::PolicyResult` is now `#[non_exhaustive]` and carries
an additive `replacement` field, so a struct literal no longer compiles outside
`cargo_orthohelp`. Build findings with the constructor and attach the optional
parts with the builders:

```rust
use cargo_orthohelp::policy::{PolicyResult, PolicySeverity, SourceLocation};

fn main() {
    let finding = PolicyResult::new(
        "agent-context-command-summary",
        "missing_summary",
        PolicySeverity::Deny,
        "Declare a concise command summary.",
    )
    .with_location(SourceLocation {
        file: "src/cli.rs".to_owned(),
        range: None,
    })
    .with_replacement("summary");

    println!(
        "{} {:?}",
        finding.code,
        finding.replacement.as_deref()
    );
}
```

`new` leaves both optional fields absent, which is what the literals did.

The attribute has a second consequence: an exhaustive pattern that names every
field of `PolicyResult` no longer compiles outside `cargo_orthohelp`, because
the struct may gain fields. Add `..` to such a pattern, or match the fields you
need:

```rust
fn summarize(finding: &PolicyResult) -> String {
    let PolicyResult { code, severity, .. } = finding;
    format!("{code} ({severity:?})")
}
```

`replacement` is canonical _usage_: its first whitespace-delimited token is the
canonical spelling and any remainder describes the value. The field is
defaulted and skipped when absent, so a report written by v0.12.0 deserializes
with `replacement = None`, a finding without one serializes exactly as before,
and `ORTHO_POLICY_REPORT_SCHEMA_VERSION` stays `"1"`.

The policy report is therefore wire-compatible rather than unchanged: a finding
that names a replacement serializes an additional `replacement` field, which a
consumer with a strict schema or a byte-exact fixture must account for.

`cargo_orthohelp::policy::ExceptionScope` is new and public. It is the one
place that decides whether an exception covers a finding, for every rule group
and the skill-manifest validator. A consumer that matches exceptions itself
should convert with `ExceptionScope::from(&exception)` or
`ExceptionScope::from_wire(&wire_exception)` and call `covers`, rather than
restating the scope and dash-normalization rules.

## Review the corrected vocabulary advice

Three corrections reach the skill-manifest validator, which shares the
off-policy table with the new vocabulary rule group:

- `--skip-confirmations` is advised towards `--force` rather than `--no-input`.
  `--no-input` means "never prompt, and fail if input is needed", so following
  the old advice would make a previously auto-confirming script start failing.
- The value an example _invokes_ is compared ignoring ASCII case, so an example
  using `--format Json` or `--format JSON` is advised towards `--json` exactly
  as `--format json` is. Skill validation reads the invocation, not the
  option's declared possible values: an example using `--format text` earns no
  advice even when the option also declares `json`, and a reference that only
  declares the option receives none either. The vocabulary rule group is
  different — it reads the declared values from agent context, so there
  `--format` is reported when the option declares `json`.
- `--format text` no longer earns advice. `--plain` is a plain-text fallback
  for when human formatting breaks machine use, not the canonical form of a
  text format.

No configuration schema changed. A consumer relying on the old advice sees
different message text in the `SkillValidationReport` that
`cargo_orthohelp::skill_validation::validate` returns, and different messages
in the `policy-report.json` of any rule group that reads the same table. A
project that added an exception to silence the `--plain` advice can remove it.

## New vocabulary rule group

`cargo_orthohelp::policy::rules::vocabulary::check_vocabulary(context, mode)`
is new. It reads a compiled agent context and reports
`agent-native.vocabulary.noncanonical-verb` for a leaf command named `info` or
`ls`, and `agent-native.vocabulary.noncanonical-flag` for
`--skip-confirmations`, and for `--format` or `--output` declaring the value
`json`. Every finding names its canonical replacement.

The group is a library API, like `check_behaviour` and `check_output`; it is
not wired into `--check-agent-native`, which evaluates configuration only. See
"Lint off-policy verbs and flags" in the
[user's guide](users-guide.md#lint-off-policy-verbs-and-flags).
