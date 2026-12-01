# Migration guide: v0.11.0 to v0.12.0

## Who should read this

Read this guide before upgrading an application or library from OrthoConfig
v0.11.0 to v0.12.0. Most applications need no code changes. The release adds
one opt-in builder method for controlling how `Fluent` isolates interpolated
values, and it changes how nested environment variables combine. Applications
that set a parent environment variable and a child under the same key must read
section 3.

## Impact at a glance

| Priority     | Area                      | What to do                                                                             |
| ------------ | ------------------------- | -------------------------------------------------------------------------------------- |
| **Required** | Dependency versions       | Update every OrthoConfig crate requirement to v0.12.0 together.                        |
| **Required** | Nested environment keys   | Read section 3 if one key is both a scalar and an object.                              |
| **Check**    | Windows path shapes       | Read section 4 if any source names or pins a Windows path, injected or process-backed. |
| **Optional** | `Fluent` isolation marks  | Call `with_use_isolating(false)` in terminals that must not show them.                 |
| **Optional** | Prebuilt consumer bundles | Passing an explicit `true` or `false` now overrides the bundle's choice.               |
| **Optional** | `extends` chain depth     | Check that no chain exceeds `MAX_EXTENDS_DEPTH` files; deeper chains error.            |
| **Check**    | Nested `cli(...)` keys    | Read section 6 if any field declares `cli(...)`; unknown keys now fail to compile.     |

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

## 4. Review Windows path shapes on an injected working directory

An injected `EnvSource` can pin a working directory, and a path the environment
names — a config-path selector, `XDG_CONFIG_HOME`, `HOME`, `USERPROFILE`,
`APPDATA`, or `LOCALAPPDATA` — resolves against it unless the path is already
complete. v0.12.0 defines _complete_ as `Path::is_absolute()` and nothing
weaker, which changes two Windows shapes. Unix-likes are unaffected: `/x` is
absolute there.

### Drive-less rooted paths

A value such as `\config.toml` or `/users/x` has a root but no drive. It names
a location on whichever drive the process has current, not on the injected
directory's drive.

Before: derived discovery kept the value as written, so the candidate landed on
the process's drive.

After: it is joined to the injected directory, and the join keeps that
directory's drive, UNC share, or verbatim prefix. Pin a fully qualified
directory, so the drive is the caller's choice rather than the runner's:

```rust
use ortho_config::MapEnv;

let env = MapEnv::new()
    .with_current_dir(r"C:\workspace")
    .with_var("DEMO_CONFIG_PATH", r"\config.toml");
```

`DEMO_CONFIG_PATH` is the selector `ConfigDiscovery` derives for the prefix
`DEMO_`; a custom selector set with `env_var` takes its own name. A selector of
`\config.toml` now resolves to `C:\config.toml`. On a UNC
(`\\server\share\workspace`) or verbatim (`\\?\C:\workspace`) directory it
resolves under that same prefix.

### Drive-relative paths

A value such as `C:config.toml` has a drive but no root. Windows resolves it
against that drive's own current directory, which is process state no injected
value can name, and `Path::join` replaces the base with it rather than
anchoring it.

Before: derived discovery passed it to `Path::join`, which discarded the
injected directory.

After: it contributes no candidate, and a home or base directory naming one is
simply dropped. A **configuration-path selector** naming one is different:
because a non-empty selector is an explicit choice, discovery records a
required error and the load fails. The selector event still reports
`state = "dropped"`, but that is telemetry, not the outcome. There is no way to
anchor the value against the injected directory, so the alternatives are
reading process state or failing the load; for an explicit selector, only the
latter keeps the choice from being silently ignored.

Derived discovery does not retry its home choice: a drive-relative `HOME`
leaves the home rung empty even when a fully qualified `USERPROFILE` is also
set. That matches the rule it already applied to a relative `HOME`, which was
resolved before anchoring and not revisited. Subcommand path discovery does
retry, because it tests each named value for usability before choosing.

### Subcommand path discovery

Subcommand path discovery has no working directory to anchor against, so it
requires `Path::is_absolute()` for a named `HOME` or `USERPROFILE` and for a
source's home or platform fallback. Both shapes are now unusable, exactly as a
plain relative value already was, and the ladder moves on to its next rung:

- `HOME` → `USERPROFILE` → `home_fallback()` keeps its order, and the first
  complete value wins. An incomplete `HOME` no longer blocks a complete
  `USERPROFILE`.
- `config_dir_fallback()` is still evaluated independently.

This applies only to the named and fallback values. On Unix-likes nothing
changes.

### What is not changed

- `ConfigPathSelector` values keep their meaning, including their spelling: the
  selector is resolved by the caller's chosen policy, which loads the path it
  supplies as written. Unlike the environment rungs, a policy selector does not
  pass through the anchoring step, so give it a fully qualified path if it must
  name a location on a particular Windows drive.
- Explicit and required explicit paths keep their spelling. They are supplied
  by the caller, who decides what they mean.
- Project roots are not reinterpreted.
- `XDG_CONFIG_DIRS` default selection is unchanged.
- In derived discovery on the process source, `current_dir()` is the process's
  own directory, so a drive-less rooted value resolves to the same location as
  before. Subcommand path discovery is different: it has no working directory,
  so a drive-less rooted `HOME` is now unusable even on the process source and
  the ladder advances to `USERPROFILE` or the fallback.

### Testing the change

A test that injects a working directory on Windows should pin a fully qualified
path. The shared injected-discovery fixture reports `C:\workspace` there; a bare
`\workspace` would leave the drive to the runner, and a relative directory
such as `workspace` would leave every anchored path relative too. A drive-less
rooted expectation is the fixture value joined to that directory, which is what
`ortho_config/tests/support/discovery_expect.rs::anchored` states.

See
[ADR-0029](adrs/adr-0029-windows-path-shapes-in-injected-working-directories.md)
for the decision and its rejected alternatives, and "Use one environment and
inject the working directory" in the
[user's guide](users-guide.md#use-one-environment-and-inject-the-working-directory)
for the interface.

## 5. Optionally check very deep `extends` chains

`ortho_config::MAX_EXTENDS_DEPTH` documents the largest number of files a single
`extends` chain may name, counting the file that starts the chain. The limit
is 64.

A chain within the limit that parses and resolves successfully loads exactly as
before. A chain that would name more than the limit now returns
`OrthoError::ExtendsDepthExceeded`, whose payload names the limit and the chain
resolved so far, before the file that would exceed the limit is read, unless
parsing, path resolution, or cycle detection stops the walk first. The loader
walks chains iteratively, so a long chain no longer risks the process stack.

A repeat among admitted files is still reported as `OrthoError::CyclicExtends`,
including at the limit. A loop whose closing edge would only be reachable
beyond the limit is reported as the depth error instead, because the extra file
is rejected before its `extends` value is read. Ancestor-first layer ordering
is unchanged.

Most applications need no action. If you maintain a generated or unusually deep
configuration chain, confirm it stays within the limit, or flatten it so that
no single chain names more than 64 files.

## 6. Correct nested `cli(...)` keys and review CLI spellings

The nested `cli(...)` group now validates its keys. It accepts `long`, `short`,
`value_name`, and `hide_in_help`, and any other key is a compile error naming
that set. Previously an unknown key was accepted and discarded, so a near miss
such as `cli(no_short)` compiled while the derived flag was still emitted.
Remove or correct every unknown key; the top-level `#[ortho_config(...)]`
namespace still discards unknown keys for forwards compatibility.

Two spelling opt-outs are new. `cli_long = false` and `cli_short = false`
withhold a derived flag, in the flat keys and in the nested `cli(long = false)`
and `cli(short = false)` forms, so the generated parser and the documentation
metadata describe only the flags that exist. Giving either key the value `true`
is rejected: omit the key to derive the spelling.

Disabling both spellings makes a field configuration-only, like `skip_cli`. The
exception is a root `config_path` field, which must keep at least one spelling
because discovery reads the parsed argument unconditionally.

## Common errors and fixes

### `ExtendsDepthExceeded`

A chain that names more than `MAX_EXTENDS_DEPTH` files fails with a message
that begins:

```plaintext
extends chain exceeds the maximum depth of 64 files:
```

The prefix is followed by the admitted chain, rendered as absolute paths joined
by ` -> `, ending at the file the loader refused to admit.

**Fix:** flatten the chain so that no single chain names more than 64 files. If
the files form a loop rather than a long chain, break the loop; a repeat among
admitted files is reported as `CyclicExtends` instead.
