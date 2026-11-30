"""Keep the release helper's Lading pin equal to the Makefile's.

`scripts/bump_version.py` delegates the whole-workspace version bump to a
pinned Lading revision, and the Makefile pins Lading separately for the publish
gate and every other release target. Two independent pins can drift: the
helper would then validate and rewrite a workspace under different rules from
the ones the release gate documents, with no failing command to show it.

This contract reads the Makefile default with a regular expression and the
helper constants with `ast`, so it never imports the helper (which would run
the module's `__main__` guard or read the local filesystem) and never executes
the Makefile.

Run via `make test-workflow-contracts`.
"""

from __future__ import annotations

import ast
import re
import shlex
import typing as typ
from pathlib import Path

REPOSITORY_ROOT = Path(__file__).resolve().parents[2]
MAKEFILE_PATH = REPOSITORY_ROOT / "Makefile"
HELPER_PATH = REPOSITORY_ROOT / "scripts" / "bump_version.py"

#: A full lowercase commit SHA. The Makefile comment explains why the pin is a
#: SHA rather than the `v0.4.0b1` tag, which can be repointed.
PINNED_SHA_RE: typ.Final[re.Pattern[str]] = re.compile(r"^[0-9a-f]{40}$")

#: The overridable Makefile default. `?=` keeps a caller's override working,
#: which is why the contract requires that assignment form rather than `=`.
_MAKEFILE_REF_RE: typ.Final[re.Pattern[str]] = re.compile(
    r"^LADING_REF\s*\?=\s*(\S+)\s*$", re.MULTILINE
)
_MAKEFILE_COMMAND_RE: typ.Final[re.Pattern[str]] = re.compile(
    r"^LADING\s*\?=\s*(.+)$", re.MULTILINE
)


def _makefile_text() -> str:
    """Return the Makefile source."""
    return MAKEFILE_PATH.read_text(encoding="utf-8")


def _makefile_ref() -> str:
    """Return the default `LADING_REF` value from the Makefile."""
    match = _MAKEFILE_REF_RE.search(_makefile_text())
    assert match is not None, (
        "Makefile declares no overridable LADING_REF default; the release "
        "pin cannot be compared with the helper's"
    )
    return match.group(1)


def _makefile_python() -> str:
    """Return the interpreter selected by the Makefile's `LADING` command."""
    match = _MAKEFILE_COMMAND_RE.search(_makefile_text())
    assert match is not None, (
        "Makefile declares no overridable LADING command; the interpreter "
        "selector cannot be compared with the helper's"
    )
    tokens = shlex.split(match.group(1))
    assert "--python" in tokens, (
        f"the Makefile LADING command names no --python selector: {tokens!r}"
    )
    index = tokens.index("--python")
    assert index + 1 < len(tokens), (
        f"the Makefile LADING command ends at --python: {tokens!r}"
    )
    return tokens[index + 1]


def _helper_tree() -> ast.Module:
    """Return the parsed helper module."""
    return ast.parse(HELPER_PATH.read_text(encoding="utf-8"))


def _assigned_value(tree: ast.Module, name: str) -> ast.expr | None:
    """Return the value assigned to the module-level *name*, if any."""
    for node in tree.body:
        if isinstance(node, ast.Assign) and any(
            isinstance(target, ast.Name) and target.id == name
            for target in node.targets
        ):
            return node.value
        if isinstance(node, ast.AnnAssign):
            target = node.target
            if isinstance(target, ast.Name) and target.id == name:
                return node.value
    return None


def _helper_string_constant(name: str) -> str:
    """Return one string constant from the helper without importing it."""
    value = _assigned_value(_helper_tree(), name)
    assert isinstance(value, ast.Constant) and isinstance(value.value, str), (
        f"scripts/bump_version.py must assign a string literal to {name}"
    )
    return value.value


def test_the_makefile_pins_a_full_commit_sha() -> None:
    """The pin must be a full lowercase commit SHA, not a moving reference."""
    ref = _makefile_ref()
    assert PINNED_SHA_RE.fullmatch(ref), (
        f"Makefile LADING_REF={ref!r} is not a full 40-hex commit SHA"
    )


def test_the_helper_uses_the_makefile_revision() -> None:
    """Both entry points must install the same Lading revision."""
    makefile_ref = _makefile_ref()
    helper_ref = _helper_string_constant("LADING_REF")
    assert helper_ref == makefile_ref, (
        "scripts/bump_version.py pins Lading at "
        f"{helper_ref!r} but the Makefile pins {makefile_ref!r}; the release "
        "helper and the publish gate would run different revisions"
    )


def test_the_helper_uses_the_makefile_interpreter() -> None:
    """Both entry points must select the same CPython for Lading."""
    makefile_python = _makefile_python()
    helper_python = _helper_string_constant("LADING_PYTHON")
    assert helper_python == makefile_python, (
        "scripts/bump_version.py selects "
        f"{helper_python!r} but the Makefile selects {makefile_python!r}; "
        "Lading 0.4 needs CPython 3.14 or later"
    )


def test_the_helper_source_url_is_derived_from_the_pin() -> None:
    """The Git source must interpolate `LADING_REF`, not repeat a literal SHA."""
    source = _assigned_value(_helper_tree(), "LADING_SOURCE")
    assert source is not None, "scripts/bump_version.py declares no LADING_SOURCE"
    referenced = {
        node.id for node in ast.walk(source) if isinstance(node, ast.Name)
    }
    assert "LADING_REF" in referenced, (
        "LADING_SOURCE does not interpolate LADING_REF, so the URL can name a "
        "different revision from the constant the pin contract checks"
    )