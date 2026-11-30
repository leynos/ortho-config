# Migration guide: v0.11.0 to v0.12.0

## Who should read this

Read this guide before upgrading an application or library from OrthoConfig
v0.11.0 to v0.12.0. Most applications need no code changes. The release adds
one opt-in builder method for controlling how `Fluent` isolates interpolated
values, and it changes how nested environment variables combine. Applications
that set a parent environment variable and a child under the same key must read
section 3.

## Impact at a glance

| Priority     | Area                      | What to do                                                               |
| ------------ | ------------------------- | ------------------------------------------------------------------------ |
| **Required** | Dependency versions       | Update every OrthoConfig crate requirement to v0.12.0 together.          |
| **Required** | Nested environment keys   | Read section 3 if one key is both a scalar and an object.                |
| **Optional** | `Fluent` isolation marks  | Call `with_use_isolating(false)` in terminals that must not show them.   |
| **Optional** | Prebuilt consumer bundles | Passing an explicit `true` or `false` now overrides the bundle's choice. |

_Table 1: Application-facing work when moving from v0.11.0 to v0.12.0._

## 1. Update dependency versions

Update the runtime crate, and any direct macro or tooling dependency, as one
unit.

Before:

```toml
[dependencies]
ortho_config = { version = "0.11.0" }
```

After:

```toml
[dependencies]
ortho_config = { version = "0.12.0" }
```

## 2. Optionally remove Unicode isolation marks from localized output

While isolation is enabled, `Fluent` wraps a placeable in an outer pair of
marks — U+2068 FIRST STRONG ISOLATE and U+2069 POP DIRECTIONAL ISOLATE — when
the message also contains literal text and the expression is a variable or
another non-literal expression. Isolation keeps right-to-left substitutions in
the intended order inside left-to-right copy, but the marks are invisible
characters that some terminals and log viewers render as boxes, and they defeat
`grep`, exact string comparison, and snapshot assertions on diagnostics.

`Fluent` adds no outer marks to a pattern that is a single placeable, such as
`name = { $name }`, nor to a direct message reference, a term reference, or a
string literal. A referenced message can still add its own marks inside its own
pattern, so code that embeds those results in its own left-to-right copy cannot
rely on the outer marks.

`FluentLocalizerBuilder::with_use_isolating` chooses the behaviour:

- Leaving the setting unset preserves each bundle's own setting, which keeps
  `Fluent`'s `true` default for resource-built bundles and keeps any supplied
  prebuilt bundle's choice. Existing output is unchanged.
- `with_use_isolating(false)` removes the marks from the consumer catalogue and
  the embedded defaults, including the built-in Clap error copy.
- `with_use_isolating(true)` restores the marks on a bundle that was built
  without them.

The value is applied once when `try_build` constructs the bundles, so setter
order does not matter and the last call wins. The option controls one `Fluent`
formatting setting; it is not bidirectional sanitization and never rewrites
catalogue text.

See "Remove Unicode isolation marks from localized output" in the
[user's guide](users-guide.md#remove-unicode-isolation-marks-from-localized-output)
for a worked example, and
[the design document](design.md#412-localization-architecture) for why a
locale-script default was rejected.

## 3. Deep-merged nested environment variables

`CsvEnv` now deep-merges nested environment variables. Sibling keys under a
shared parent coexist instead of one nested object replacing another, so
`APP_DATABASE__URL` and `APP_DATABASE__POOL_SIZE` both contribute to the same
`database` object. Three-level keys and CSV values at nested leaves follow the
same rule.

A key that one variable sets as a scalar and another sets as an object now
fails with an `environment key ... conflicts` error. Previously the winner
depended on enumeration order, which is not portable across platforms and can
change between runs. Affected configurations must remove the unintended
variable, or rename one side so the parent and the leaf no longer overlap.

See "Merge nested environment variables" in the
[user's guide](users-guide.md#merge-nested-environment-variables) for the merge
rules, the diagnostic, and a worked example.
