#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.13"
# dependencies = []
# ///
"""Synchronize workspace and crate versions through the pinned Lading CLI.

A whole-workspace release must move the root version, every member manifest,
the published dependency requirements, configured documentation fences, and the
lockfile together. Reimplementing that here let a member pattern reach outside
the workspace: `workspace.members` was expanded with `Path.glob`, directory
symlinks were followed, and each matched manifest was rewritten in place.

This wrapper delegates the bump to a pinned Lading revision instead. Lading
validates every declared member and documentation pattern lexically, proves
each write target stays beneath the canonical workspace root without traversing
a symlink, requires regular files, and computes the complete write plan before
it changes the first manifest. A rejected plan exits with a ``Preflight
error:`` diagnostic and leaves the workspace untouched.

The wrapper accepts one strict SemVer 2.0.0 version and an optional
``--dry-run``. Lading's own validator accepts a leading-zero core component
such as ``01.2.3``, so the wrapper rejects that before delegation can write it.
``uvx`` fetches the pinned revision on first use, so the first run needs
network access.

Examples
--------
Preview a bump without writing files:
    ./scripts/bump_version.py 1.2.3 --dry-run

Apply the bump:
    ./scripts/bump_version.py 1.2.3
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

#: The Lading revision that implements the bump confinement preflight. It is
#: the `v0.4.0b1` tag commit and the merge commit of leynos/lading#411.
LADING_REF = "656506d5a8ee5bd2822c28004436c2a50e77b01c"
#: Lading 0.4 requires CPython 3.14 or later, so name the interpreter instead
#: of leaving it to whichever `uv` finds first.
LADING_PYTHON = "cpython@3.14"
#: The exact Git source `uvx` installs the pinned revision from.
LADING_SOURCE = f"git+https://github.com/leynos/lading@{LADING_REF}"

#: SemVer 2.0.0 from <https://semver.org>, including prerelease and build
#: identifiers. The wrapper checks it because Lading's validator accepts a
#: leading-zero core component and would write it into every manifest.
SEMVER_PATTERN = re.compile(
    r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
    r"(?:-(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)"
    r"(?:\.(?:0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*))*)?"
    r"(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$"
)


def is_semver(version: str) -> bool:
    """Return whether *version* is strict SemVer 2.0.0.

    Parameters
    ----------
    version
        Candidate version string.

    Returns
    -------
    bool
        ``True`` only for a well-formed semantic version. Leading zeroes in a
        core component, a missing component, or an empty identifier are
        rejected.

    Examples
    --------
    >>> is_semver("1.2.3")
    True
    >>> is_semver("1.2.3-rc.1+build.5")
    True
    >>> is_semver("01.2.3")
    False
    """
    return SEMVER_PATTERN.fullmatch(version) is not None


def build_lading_command(version: str, root: Path, *, dry_run: bool) -> list[str]:
    """Return the `uvx` command that runs the pinned Lading bump.

    Parameters
    ----------
    version
        Target semantic version, passed through to Lading unvalidated.
    root
        Workspace root to hand to Lading as ``--workspace-root``.
    dry_run
        Append ``--dry-run`` when true so Lading reports the plan without
        writing any target.

    Returns
    -------
    list[str]
        The argument list for `subprocess.run`.

    Examples
    --------
    >>> build_lading_command("1.2.3", Path("workspace"), dry_run=False) == [
    ...     "uvx",
    ...     "--python",
    ...     LADING_PYTHON,
    ...     "--from",
    ...     LADING_SOURCE,
    ...     "lading",
    ...     "bump",
    ...     "1.2.3",
    ...     "--workspace-root",
    ...     str(Path("workspace")),
    ... ]
    True
    >>> build_lading_command("1.2.3", Path("workspace"), dry_run=True)[-1]
    '--dry-run'
    """
    command = [
        "uvx",
        "--python",
        LADING_PYTHON,
        "--from",
        LADING_SOURCE,
        "lading",
        "bump",
        version,
        "--workspace-root",
        str(root),
    ]
    if dry_run:
        command.append("--dry-run")
    return command


def _usage(argv: list[str]) -> str:
    """Return the usage message naming the invoked program.

    Parameters
    ----------
    argv
        Raw command-line arguments; ``argv[0]`` names the program when
        present.

    Returns
    -------
    str
        A one-line usage message.

    Examples
    --------
    >>> _usage(["scripts/bump_version.py"])
    'Usage: bump_version.py <version> [--dry-run]'
    """
    program = Path(argv[0]).name if argv else "bump_version.py"
    return f"Usage: {program} <version> [--dry-run]"


def _validate_args_and_setup(argv: list[str]) -> tuple[str, Path, bool] | None:
    """Validate the command line and resolve the workspace root.

    Parameters
    ----------
    argv
        Raw command-line arguments. The accepted shape is
        ``<program> <version> [--dry-run]``, where ``version`` is strict
        SemVer 2.0.0.

    Returns
    -------
    tuple[str, Path, bool] | None
        The version, repository root, and dry-run flag when the arguments are
        valid; ``None`` after printing a diagnostic when they are not.

    Examples
    --------
    >>> version, root, dry_run = _validate_args_and_setup(
    ...     ["bump_version.py", "1.2.3"]
    ... )
    >>> version, dry_run, isinstance(root, Path)
    ('1.2.3', False, True)
    >>> _validate_args_and_setup(["bump_version.py", "1.2.3", "--dry-run"])[2]
    True
    """
    if len(argv) not in (2, 3):
        print(_usage(argv), file=sys.stderr)
        return None
    version = argv[1]
    if version.startswith("-"):
        print(_usage(argv), file=sys.stderr)
        return None
    if not is_semver(version):
        print(
            f"Error: {version!r} is not a valid semantic version",
            file=sys.stderr,
        )
        return None
    dry_run = False
    if len(argv) == 3:
        if argv[2] != "--dry-run":
            print(_usage(argv), file=sys.stderr)
            return None
        dry_run = True
    root = Path(__file__).resolve().parent.parent
    return version, root, dry_run


def main(argv: list[str]) -> int:
    """Run the pinned Lading bump and return its exit status.

    Parameters
    ----------
    argv
        Command-line arguments where ``argv[1]`` is the target semantic
        version and an optional ``--dry-run`` may follow it.

    Returns
    -------
    int
        Zero on success, the child status when Lading rejects or fails, and
        one when the arguments are invalid or `uvx` is unavailable.

    Examples
    --------
    >>> main(["bump_version.py", "1.2.3"])  # doctest: +SKIP
    0
    """
    result = _validate_args_and_setup(argv)
    if result is None:
        return 1
    version, root, dry_run = result
    command = build_lading_command(version, root, dry_run=dry_run)
    try:
        completed = subprocess.run(command, check=False)
    except FileNotFoundError:
        print(
            "Error: uvx not found; install uv to run the release helper",
            file=sys.stderr,
        )
        return 1
    return completed.returncode


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main(sys.argv))