# Architectural decision record (ADR) 0040: Record visible clap choices

## Status

Accepted on 2026-12-31. Documentation intermediate representation (IR) 2.2
records the visible choices declared by eligible clap parsers.

## Date

2026-12-31

## Context and problem statement

A command can accept `--output json` and `--output yaml` through a clap
`ValueEnum` without repeating either spelling in an OrthoConfig attribute. The
vocabulary rules described in
[ADR-0008](adr-0008-agent-native-policy-configuration.md) could miss that
option. Guessing from the flag name would also flag a path called `--output`.

## Options considered

Requiring a `value_enum` marker misses enums that clap detects automatically.
Requiring every field to implement `ValueEnum` would reject ordinary strings.
Probing every type would impose parser requirements on documentation-only
fields. Constructing commands or evaluating explicit parser expressions would
run unrelated application code during documentation generation.

## Decision outcome

Keep the existing `CliMetadata.possible_values` vector. Switches and explicit
`value_parser` declarations yield no CLI choices. Preserve the existing boolean
choices for value-taking flags and honour any OrthoConfig value type override,
including an empty enumeration. Never combine competing lists.

For the remaining fields, require a declared clap long or short option. Exclude
positional arguments, skipped clap fields, flattened groups and subcommands. A
declaration that hides possible values suppresses the fallback. The OrthoConfig
loader's `skip_cli` alone does not remove a declared clap flag.

The derive unwraps `Option` and `Vec` recursively to a scalar path. Boolean
leaves and other generic containers are outside this fallback. Generated code
selects the parser with clap's `value_parser!` and reads its possible values.
The hidden conversion helper retains visible canonical names in parser order.
Skipped variants contribute nothing. Filtering hidden records and omitting
aliases keeps help and agent metadata consistent. An absent set of choices
provides no evidence for a vocabulary finding.

## Consequences

The IR minor version separates caches while preserving the wire shape.
Agent-context and policy report schemas remain at version 1. Non-empty choices
can change a custom or list input to an enum. Only `CliMetadata.multiple`
retains repetition. Existing policy checks can now produce new findings,
including failures under deny enforcement, or recognize counter-evidence. See
the [migration notes](../unreleased-migration-notes.md).

An implicit parser factory can run application code. Hidden values, aliases and
explicit parsers can still leave policy checks without evidence. Authors can
supply an explicit enum override through field metadata for agents.

The contract depends on clap's parser selection and downstream serialization.
Derive tests, executable fixtures, cache checks and behavioural scenarios
exercise those boundaries. A separate formal model would assume the parser
behaviour that these tests need to observe.
