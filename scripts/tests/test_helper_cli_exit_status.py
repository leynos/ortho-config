"""The exit status both helper CLIs hand their caller.

Make treats a recipe's status as the gate's result, and CI treats Make's.
Both scripts return `1` from a command on failure, which is only a failure
if it reaches the process exit status, and cyclopts did not apply a
command's return value there until 4.0. On the 2.9 floor the scripts
declared, `app()` alone exited `0` while reporting a failure — a self-test
that could never fail the step it exists to guard.

These tests launch each script as a child process in the environment the
Makefile gives it, so they observe the status Make would see. Each case
selects a path that fails before any tool runs, which keeps them
independent of a Whitaker installation.

Which test discriminates matters. Cyclopts 4.0 and later apply the return
value themselves, so the launch case passes on a bare `app()` under the
declared floor and is not what rejects that implementation: the entry-point
and floor readings do, and both were shown to fail against the bare call.
The launch case is kept because it is the only test that observes the real
process status; the readings explain any failure it reports.
"""

from __future__ import annotations

import pathlib
import subprocess
import typing as typ

import pytest

SCRIPT_DIRECTORY: typ.Final[pathlib.Path] = pathlib.Path(__file__).resolve().parents[1]
SCRIPTS: typ.Final[tuple[str, ...]] = (
    "verify_windows_complexity_gate.py",
    "whitaker_windows_target.py",
)

#: Arguments that fail without depending on the host's Whitaker state. The
#: verifier's launcher cannot be found. The target helper is given an
#: installer path of its own, which is surveyed instead of the one on `PATH`,
#: so the run reports the missing installer rather than this machine's
#: installed toolchains.
FAILING_ARGUMENTS: typ.Final[dict[str, tuple[str, ...]]] = {
    "verify_windows_complexity_gate.py": (
        "--whitaker",
        "no-such-launcher-for-testing",
        "--target",
        "x86_64-pc-windows-msvc",
    ),
    "whitaker_windows_target.py": (
        "check",
        "--installer",
        "/nonexistent-installer-for-testing",
        "--target",
        "x86_64-pc-windows-msvc",
    ),
}


def run_script(script: str) -> subprocess.CompletedProcess[str]:
    """Launch *script* the way the Makefile does, and return the process.

    The Makefile invokes each through `uv run --script`, which is what
    supplies the script block's cyclopts. Running the file under the test
    interpreter instead would fail on a missing import, which exits non-zero
    for a reason that is not the contract under test.

    Parameters
    ----------
    script : str
        The script's file name under `scripts/`.

    Returns
    -------
    subprocess.CompletedProcess
        The finished process, with both streams captured.
    """
    return subprocess.run(
        ["uv", "run", "--script", str(SCRIPT_DIRECTORY / script), *FAILING_ARGUMENTS[script]],
        capture_output=True,
        text=True,
        check=False,
    )


#: The prefix each script's own failure handler prints. A non-zero status
#: from `uv` itself — a resolution failure, a missing interpreter — does not
#: carry this, so asserting it separates the helper's failure from the
#: launcher's.
FAILURE_PREFIX: typ.Final[dict[str, str]] = {
    "verify_windows_complexity_gate.py": "windows complexity gate: ",
    "whitaker_windows_target.py": "whitaker windows target: ",
}


@pytest.mark.parametrize("script", SCRIPTS)
def test_a_failing_command_exits_non_zero(script: str) -> None:
    """A reported failure must reach the process exit status.

    This observes the status Make would see. Under the declared floor the
    bare call also passes here, so it is the readings below that reject
    that implementation; this case catches a different class of defect,
    such as a failure swallowed before it becomes a return value.

    The helper's own diagnostic is required as well as a non-zero status:
    otherwise a `uv` that failed to resolve the script's dependencies would
    satisfy the assertion without the helper having run at all.
    """
    completed = run_script(script)
    assert completed.returncode != 0, (
        f"{script} reported a failure and exited "
        f"{completed.returncode}: {completed.stdout}{completed.stderr}"
    )
    output = completed.stdout + completed.stderr
    assert FAILURE_PREFIX[script] in output, (
        f"{script} exited {completed.returncode} without its own diagnostic: {output}"
    )


@pytest.mark.parametrize("script", SCRIPTS)
def test_the_entry_point_raises_the_command_result(script: str) -> None:
    """The status comes from the command's value, not from a bare call.

    Reading the entry point is weaker than the launch above, which is why
    both exist: this one names the cause and fails on the exact line a
    future edit would revert, while the launch proves the effect.
    """
    source = (SCRIPT_DIRECTORY / script).read_text(encoding="utf-8")
    assert "raise SystemExit(app())" in source, (
        f"{script} calls app() without handing its result to the exit status"
    )
    assert "\n    app()\n" not in source, (
        f"{script} still has a bare app() call in its entry point"
    )


@pytest.mark.parametrize("script", SCRIPTS)
def test_the_declared_floor_is_one_that_returns_the_status(script: str) -> None:
    """The floor admits only cyclopts versions whose CLI contract this holds.

    `raise SystemExit(app())` works everywhere, but the floor is stated
    where `app()`'s return value is the documented contract, so a reader
    is not relying on behaviour the pinned range never promised.
    """
    source = (SCRIPT_DIRECTORY / script).read_text(encoding="utf-8")
    assert 'dependencies = ["cyclopts>=4"]' in source, (
        f"{script} declares a cyclopts floor below 4"
    )
