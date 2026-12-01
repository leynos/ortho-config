"""Controlled inputs for the sccache wiring contract's self-tests.

The contract's readers take the workflows and the developers' guide from
fixed paths, so a test that merely inspected the real files could not tell
a working reader from one that ignores its policy constants. These fakes
supply the two inputs those self-tests need instead:

- ``guide_naming`` returns an object with the guide's read interface whose
  text the caller chose, so the guide sweep can be driven with prose the
  repository does not contain.
- ``reader_for`` turns a synthetic workflow document into the zero-argument
  reader that ``sccache_workflows.workflow_text`` is monkeypatched to, so
  the parsed view and the discovery are exercised on the way through.

No helper here asserts anything; the assertions stay in ``sccache_checks``.
The module is support code, so it names no ``test_*`` functions and holds
no doctest examples.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import typing as typ
from pathlib import Path

from sccache_workflows import SETUP_RUST, SHARED_ACTIONS_PREFIX


class Guide:
    """Provide the developers' guide's text through the Path read interface."""

    name = "developers-guide.md"

    def __init__(self, text: str) -> None:
        """Store the prose this guide stand-in returns."""
        self._text = text

    def read_text(self, encoding: str = "utf-8") -> str:
        """Return the supplied prose, ignoring the encoding."""
        del encoding
        return self._text


def guide_naming(text: str) -> Path:
    """Return a path whose `read_text` yields the supplied prose."""
    return typ.cast("Path", Guide(text))


def reader_for(document: dict[str, str]) -> typ.Callable[[], dict[str, str]]:
    """Return a workflow-text reader yielding the supplied document."""

    def read() -> dict[str, str]:
        """Return the supplied workflow document."""
        return document

    return read


def single_reference_document(path: str, ref: str) -> dict[str, str]:
    """Return a document whose only shared-actions reference is `path@ref`."""
    return {
        "controlled.yml": (
            "jobs:\n"
            "  build:\n"
            "    steps:\n"
            f"      - uses: {SHARED_ACTIONS_PREFIX}{path}@{ref}\n"
        )
    }


def setup_and_exempt_document(
    common: str, other: str, exempt_path: str
) -> dict[str, str]:
    """Return a document pinning setup-rust at `common` and an exempt path at `other`."""
    return {
        "ci.yml": (
            f"      - uses: {SHARED_ACTIONS_PREFIX}"
            f".github/actions/setup-rust@{common}\n"
            f"      - uses: {SHARED_ACTIONS_PREFIX}{exempt_path}@{other}\n"
        )
    }


def two_documents_sharing_a_job_name() -> dict[str, str]:
    """Return two documents whose only Rust job shares one identifier."""
    return {
        "first.yml": (
            "jobs:\n"
            "  build-test:\n"
            "    steps:\n"
            f"      - uses: {SETUP_RUST}{'a' * 40}\n"
        ),
        "second.yml": (
            "jobs:\n"
            "  build-test:\n"
            "    steps:\n"
            f"      - uses: {SETUP_RUST}{'b' * 40}\n"
        ),
    }