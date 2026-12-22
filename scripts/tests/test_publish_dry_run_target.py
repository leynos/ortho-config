"""Run `make publish-dry-run` against stand-ins and watch what it invokes."""

from __future__ import annotations

import shutil
import subprocess
import sys
import typing as typ
from pathlib import Path

import pytest

pytestmark = pytest.mark.skipif(
    sys.platform == "win32" or shutil.which("make") is None,
    reason="the stand-ins are POSIX shell scripts",
)

REPOSITORY = Path(__file__).resolve().parents[2]

#: Records its own name and arguments, fails when told to, and answers the two
#: queries the recipe captures.
STAND_IN: typ.Final[str] = """#!/bin/sh
name=$(basename "$0")
echo "$name $*" >> "$CALLS"
case "$name $*" in
  *"$FAIL_ON"*) exit 1 ;;
esac
case "$*" in
  *"next_publish_version.py --packages") echo "-p leaf -p dependent" ;;
  *next_publish_version.py) echo "9.9.9" ;;
esac
"""


def _dry_run(
    tmp_path: Path, *flags: str, fail_on: str = "nothing fails"
) -> tuple[int, list[str]]:
    """Run the target with stand-ins; return its status and their calls."""
    for name in ("python", "lading", "cargo"):
        stand_in = tmp_path / name
        stand_in.write_text(STAND_IN, encoding="utf-8")
        stand_in.chmod(0o755)
    calls = tmp_path / "calls"
    make = shutil.which("make")
    assert make is not None, "make is required"
    completed = subprocess.run(  # noqa: S603 - fixed argv, no shell
        [
            make,
            "--no-print-directory",
            *flags,
            "publish-dry-run",
            f"PYTHON={tmp_path / 'python'}",
            f"LADING={tmp_path / 'lading'}",
            f"CARGO={tmp_path / 'cargo'}",
        ],
        cwd=REPOSITORY,
        env={"PATH": "/usr/bin:/bin", "CALLS": str(calls), "FAIL_ON": fail_on},
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )
    made = calls.read_text(encoding="utf-8") if calls.exists() else ""
    return completed.returncode, made.splitlines()


def test_makes_dry_run_invokes_nothing(tmp_path: Path) -> None:
    """`make -n` must not choose, bump or publish.

    Make runs a recipe line that names `$(MAKE)` even under `-n`, which once
    let a dry run rewrite the checkout.
    """
    status, calls = _dry_run(tmp_path, "-n")
    assert status == 0, f"expected success, got status {status}"
    assert calls == [], f"expected no command to run: {calls}"


def test_the_target_bumps_publishes_and_then_packages_the_whole_plan(
    tmp_path: Path,
) -> None:
    """The bumped version reaches the bump, and every crate is packaged."""
    status, calls = _dry_run(tmp_path)
    assert status == 0, f"expected success, got status {status}: {calls}"
    order = [call.split()[0] for call in calls]
    assert order == ["python", "python", "lading", "python", "cargo"], (
        f"expected choose, bump, publish, select, package: {calls}"
    )
    assert calls[1].endswith("bump_version.py 9.9.9"), (
        f"expected the chosen version to be bumped to: {calls[1]}"
    )
    packaged = "cargo package --allow-dirty --registry crates-io -p leaf -p dependent"
    assert calls[-1] == packaged, f"expected the whole plan: {calls[-1]}"


@pytest.mark.parametrize(
    ("fail_on", "reached"),
    [
        pytest.param("next_publish_version.py", 1, id="choosing"),
        pytest.param("bump_version.py", 2, id="bumping"),
        pytest.param("lading publish", 3, id="publishing"),
        pytest.param("--packages", 4, id="selecting"),
    ],
)
def test_a_failed_step_stops_the_target(
    tmp_path: Path, fail_on: str, reached: int
) -> None:
    """No later step runs after a failure, and the target reports it."""
    status, calls = _dry_run(tmp_path, fail_on=fail_on)
    assert status != 0, f"expected a failure when {fail_on} fails"
    assert len(calls) == reached, f"expected {reached} calls, saw {calls}"
