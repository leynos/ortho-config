"""Diagnostics from the bounded toolchain command runner.

``run_command`` wraps ``subprocess.run`` with a deadline. A checked command
that exits non-zero raises ``subprocess.CalledProcessError``, whose string
form names the command and status but not the captured output. These tests
pin that the lookup error carries the captured stderr, falls back to stdout
when stderr is empty, and that ``check=False`` still returns the process.

Run via ``make test``, which collects ``scripts/tests`` through
``PYTEST_FLAGS``.
"""

from __future__ import annotations

import pathlib
import sys

import pytest

SCRIPT_DIRECTORY: pathlib.Path = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPT_DIRECTORY) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIRECTORY))

# The script directory is not a package, so the import follows the path
# insertion above; E402 is expected here and nowhere else.
from whitaker_channel_model import ToolchainLookupError  # noqa: E402
from whitaker_toolchain import run_command  # noqa: E402


def test_checked_failure_reports_captured_stderr() -> None:
    """A checked failure names the non-zero status and the captured reason."""
    argv = [
        sys.executable,
        "-c",
        "import sys; sys.stderr.write('target add failed\\n'); sys.exit(4)",
    ]
    with pytest.raises(ToolchainLookupError, match="target add failed") as caught:
        run_command(argv, deadline=30, check=True)
    assert "exit status 4" in str(caught.value), (
        f"the diagnostic must name the exit status: {caught.value}"
    )


def test_checked_failure_falls_back_to_stdout() -> None:
    """A failure that printed only to stdout still shows its diagnostic."""
    argv = [
        sys.executable,
        "-c",
        "import sys; sys.stdout.write('stdout reason\\n'); sys.exit(5)",
    ]
    with pytest.raises(ToolchainLookupError, match="stdout reason") as caught:
        run_command(argv, deadline=30, check=True)
    assert "exit status 5" in str(caught.value), (
        f"the diagnostic must name the exit status: {caught.value}"
    )


def test_unchecked_failure_still_returns_the_process() -> None:
    """The dry-run recovery path needs the failing process, not an exception."""
    argv = [
        sys.executable,
        "-c",
        "import sys; sys.stderr.write('dry run failed\\n'); sys.exit(7)",
    ]
    completed = run_command(argv, deadline=30, check=False)
    assert completed.returncode == 7, (
        f"the failing process must be returned unchanged: {completed.returncode}"
    )
    assert "dry run failed" in completed.stderr, (
        f"the captured stderr must be returned: {completed.stderr!r}"
    )
