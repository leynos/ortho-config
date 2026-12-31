"""Shared helpers for the ``package-workspace`` behavioural tests.

The text contracts and the behavioural tests both run the real Make target
against the isolated fixture workspace. The helpers live here so neither test
module repeats the copy, the environment, or the invocation, and so each
module stays within the repository's 400-line ceiling.

The fixture is copied into pytest's temporary directory and the nested make
run is launched with a fixed argument vector and no shell.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import typing as typ
from pathlib import Path

REPOSITORY_ROOT: typ.Final[Path] = Path(__file__).resolve().parents[2]
MAKEFILE_PATH: typ.Final[Path] = REPOSITORY_ROOT / "Makefile"
FIXTURE_WORKSPACE: typ.Final[Path] = (
    REPOSITORY_ROOT / "tests" / "fixtures" / "package_workspace"
)
VERIFY_TARGET: typ.Final[str] = "package-workspace"

#: The synthetic version the fixture workspace declares.
FIXTURE_VERSION: typ.Final[str] = "9.9.9"

#: How long one packaging run may take. A cold compile-admission queue can
#: stall the five tiny verification builds for minutes; hosted CI runs them in
#: seconds. The bound still stops a hung Cargo call.
PACKAGE_TIMEOUT_SECONDS: typ.Final[int] = 1800


def copy_fixture_workspace(tmp_path: Path) -> Path:
    """Copy the tracked fixture workspace into *tmp_path* and return the copy.

    Parameters
    ----------
    tmp_path : Path
        The test's temporary directory.

    Returns
    -------
    Path
        The writable workspace copy that the target runs in.
    """
    destination = tmp_path / "package_workspace"
    shutil.copytree(FIXTURE_WORKSPACE, destination)
    return destination


def make_environment() -> dict[str, str]:
    """Return the environment for a nested ``make`` run of the target.

    ``CARGO_NET_OFFLINE`` keeps the fixture independent of any registry, and
    ``CARGO_TERM_COLOR`` makes the diagnostics the assertions read plain text.
    The outer Make's job-server variables and any inherited
    ``CARGO_TARGET_DIR`` are removed so the nested run does not inherit them.
    """
    environment = {
        **os.environ,
        "CARGO_NET_OFFLINE": "true",
        "CARGO_TERM_COLOR": "never",
    }
    for variable in ("MAKEFLAGS", "MFLAGS", "CARGO_TARGET_DIR"):
        environment.pop(variable, None)
    return environment


def run_package_workspace(
    make: str, workspace: Path, *overrides: str
) -> subprocess.CompletedProcess[str]:
    """Run the repository's ``package-workspace`` target against *workspace*.

    Parameters
    ----------
    make : str
        The resolved make executable.
    workspace : Path
        The workspace copy to package.
    *overrides : str
        Extra ``NAME=VALUE`` arguments passed to make.

    Returns
    -------
    subprocess.CompletedProcess
        The finished make process with both streams captured as text.
    """
    return subprocess.run(  # noqa: S603 - resolved executable, fixed argv, no shell.
        [
            make,
            "--no-print-directory",
            "--file",
            str(MAKEFILE_PATH),
            VERIFY_TARGET,
            *overrides,
        ],
        cwd=workspace,
        env=make_environment(),
        capture_output=True,
        text=True,
        check=False,
        timeout=PACKAGE_TIMEOUT_SECONDS,
    )
