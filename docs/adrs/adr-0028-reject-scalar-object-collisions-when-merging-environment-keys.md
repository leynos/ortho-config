# Architectural decision record (ADR) 0028: Reject scalar–object collisions when merging environment keys

## Status

Accepted.

Date: 2026-11-29.

## Context and problem statement

`CsvEnv` turns each environment variable into a nested `figment` dictionary and
combines those dictionaries before Figment reads them. Generated loaders use
`split("__")`, so `APP_DATABASE__URL` and `APP_DATABASE__POOL_SIZE` both build
a top-level `database` object.

A shallow combine, `Dict::extend`, let the later object replace the earlier
one, so sibling variables silently lost values (issue #440). A recursive merge
fixed that, but left the harder case undefined: one variable may name a parent
as a leaf (`APP_DATABASE=postgres://…`) while another names a child
(`APP_DATABASE__URL=…`). Figment's own `merge()` resolves such a pair by
replacing one side with the other.

Replacement makes the result depend on enumeration order. Process environments
have no portable order, and the injectable `ScanEnvSource` adapters used by
tests enumerate a hash map, whose order varies per process. A configuration
that loads differently between runs is worse than one that refuses to load.

## Decision drivers

- Sibling nested keys must always coexist; a shared parent must never discard a
  value supplied by another variable.
- The result must not depend on the order in which variables are enumerated.
- A genuine ambiguity must be reported rather than guessed, and the report must
  identify the key and the two shapes a user has to reconcile.
- Diagnostics should use one vocabulary across providers; the file loader
  already names value kinds when reporting a non-string `extends` value.
- The rule belongs to the environment provider, not to the declarative
  `serde_json` merge engine, which has different layer semantics.

## Options considered

### Option A: Keep Figment's replace-on-mismatch behaviour

Leaves the merge deep but order-dependent. The same variables could produce a
scalar or an object configuration on different runs, and no diagnostic would
point at the cause. Rejected.

### Option B: Prefer the object and discard the scalar

Deterministic, but silently drops a value the user set. A parent scalar is
often a deliberate URL or DSN, so discarding it breaks working configurations
without explanation. Rejected.

### Option C: Report the collision as an error

Deep-merge objects, replace equal leaves, and reject an object paired with a
leaf. The error names the dotted path and both type names, so the user can
rename or move one variable. Deterministic because both visitation orders reach
the same conflict and the message canonicalizes the object first. Accepted.

## Decision outcome

`CsvEnv::collect_data` merges each variable's nested dictionary with
`csv_env::merge::merge_dicts`, which applies these rules at every depth:

- two objects keep the union of their keys, merged recursively;
- a key present only in the incoming dictionary is inserted;
- two leaves at one key take the incoming value, matching Figment's `merge()`
  precedence; and
- an object paired with a leaf returns a `figment::error::Error` that names the
  dotted key path and both type names, and records the path in `Error::path`.

The helper is private to the `csv_env` module. It is not exported, not shared
with `declarative::merge` (which merges `serde_json::Value` layers under the
`serde_json` feature), and not a general-purpose dictionary merge.

### Consequences

- Sibling nested variables coexist deterministically, including three-level
  keys and CSV values at nested leaves.
- A configuration that previously relied on a parent scalar winning against a
  child object now fails with a diagnostic instead of loading order-dependently.
- The determinism guarantee is per conflicting pair. Several independent
  object/leaf conflicts report the first one encountered, so the named path can
  vary between visitation orders although every order fails.
- Equal leaves still replace, so repeated mappings of one key keep Figment's
  last-wins precedence rather than becoming errors. That leaf rule remains
  order-dependent by design and is outside the collision guarantee.
- The type names are duplicated from `file::extends` rather than shared, to
  keep the provider independent of the file loader; both lists must stay in
  step.

## Architectural rationale

The environment provider is an adapter at the configuration boundary. Its job
is to present a faithful, deterministic document to Figment, not to choose
between contradictory user inputs. Reporting the conflict keeps policy out of
the adapter and gives the application a typed error it can surface without
parsing prose. Keeping the merge private preserves the existing module
boundaries: `declarative::merge` merges explicitly ordered layers, where
last-wins is meaningful, while environment variables arrive unordered and
require a commutative rule.

## References

- [Issue #440: Deep-merge sibling nested keys in `CsvEnv`](https://github.com/leynos/ortho-config/issues/440).
- [Design document §4.9](../design.md#49-comma-separated-environment-lists).
- [Users' guide: merge nested environment variables](../users-guide.md#merge-nested-environment-variables).
- [Developers' guide: environment access boundary](../developers-guide.md#environment-access-boundary).
- [Issue #412: injectable environment source](https://github.com/leynos/ortho-config/issues/412).
