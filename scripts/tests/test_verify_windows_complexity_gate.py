"""Behaviour of the Windows complexity self-test.

``scripts/verify_windows_complexity_gate.py`` is the evidence that the
Windows-target complexity gate still fails when it should. A real run only
ever takes the happy path, because the probe is built to produce exactly the
output the verifier wants. Each refusal matters, though: a verifier that
accepted a build which merely warned would report a gate that does not gate.

The gate run below is replaced with crafted outputs, one per refusal, so each
branch is reached and its message asserted. The real probe is exercised by CI
through ``make check-windows-complexity-gate``.
"""

from __future__ import annotations

import pathlib
import subprocess
import sys
import types
import typing as typ

import pytest

SCRIPT_DIRECTORY = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPT_DIRECTORY) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIRECTORY))

# The script directory is not a package, so the import follows the path
# insertion above; E402 is expected here and nowhere else.
from verify_windows_complexity_gate import (  # noqa: E402
    GateVerificationError,
    accept_in_limit,
    reject_over_limit,
    run_gate,
    verify,
)

#: The limit the workspace configures, which the fakes echo.
LIMIT = 9

#: A diagnostic shaped like the lint's, naming the probe's over-limit example.
OVER_LIMIT_DIAGNOSTIC = (
    "error: `over_limit` has a cognitive complexity of 11 (limit 9).\n"
    "error: could not compile `windows_complexity_probe` (lib) due to 1 error.\n"
)


def finished(returncode: int, output: str = "") -> subprocess.CompletedProcess[str]:
    """Return a finished probe shaped like the gate's boundary.

    Parameters
    ----------
    returncode : int
        The exit status the fake reports.
    output : str
        Everything the fake wrote; the gate writes its diagnostics to standard
        error, and the verifier reads both streams together.

    Returns
    -------
    subprocess.CompletedProcess
        The record, with *output* on standard error.
    """
    return subprocess.CompletedProcess([], returncode, "", output)


@pytest.fixture()
def gate(monkeypatch: pytest.MonkeyPatch) -> typ.Callable[..., list[bool]]:
    """Script the gate runs and record which direction each one asked for.

    Parameters
    ----------
    monkeypatch : pytest.MonkeyPatch
        Pytest's scoped attribute patcher.

    Returns
    -------
    callable
        A function taking the results the next runs should return, and
        returning the list of `over_limit` flags those runs carried.
    """
    results: list[subprocess.CompletedProcess[str]] = []
    calls: list[bool] = []

    def fake_run_gate(*, whitaker: str, target: str, over_limit: bool):
        """Return the next scripted result and record the direction asked for.

        Parameters
        ----------
        whitaker : str
            The launcher, unused.
        target : str
            The triple, unused.
        over_limit : bool
            Whether the over-limit feature was requested.

        Returns
        -------
        subprocess.CompletedProcess
            The next scripted result.
        """
        calls.append(over_limit)
        if not results:
            raise AssertionError("the test scripted too few gate runs")
        return results.pop(0)

    monkeypatch.setattr("verify_windows_complexity_gate.run_gate", fake_run_gate)
    monkeypatch.setattr(
        "verify_windows_complexity_gate.configured_limit", lambda _text: LIMIT
    )

    def script(*items: subprocess.CompletedProcess[str]) -> list[bool]:
        """Queue the results the next gate runs should return.

        Parameters
        ----------
        *items : subprocess.CompletedProcess
            The results, in call order.

        Returns
        -------
        list of bool
            The direction flags recorded so far.
        """
        results.extend(items)
        return calls

    return script


def test_the_in_limit_build_must_pass(
    gate: typ.Callable[..., list[bool]],
) -> None:
    """A non-zero in-limit build is a gate failure, not a warning.

    The in-limit example proves the gate is not rejecting everything; if it
    does not build, the probe proves nothing.
    """
    gate(finished(1, "error: something else\n"))
    with pytest.raises(GateVerificationError, match="in-limit example did not pass"):
        accept_in_limit(whitaker="w", target="t")


def test_a_passing_in_limit_build_is_accepted(
    gate: typ.Callable[..., list[bool]],
) -> None:
    """The passing direction returns quietly and asks for the default build."""
    calls = gate(finished(0))
    accept_in_limit(whitaker="w", target="t")
    assert calls == [False], f"the in-limit run enables no feature: {calls}"


def test_the_over_limit_build_must_be_reported(
    gate: typ.Callable[..., list[bool]],
) -> None:
    """A zero exit means the gate let an over-limit function through."""
    gate(finished(0))
    with pytest.raises(GateVerificationError, match="over-limit example passed"):
        reject_over_limit(whitaker="w", target="t", limit=LIMIT)


def test_a_failure_without_a_diagnostic_is_rejected(
    gate: typ.Callable[..., list[bool]],
) -> None:
    """A build that failed for another reason has not demonstrated the gate."""
    gate(finished(1, "error: could not compile `windows_complexity_probe`\n"))
    with pytest.raises(GateVerificationError, match="without a complexity diagnostic"):
        reject_over_limit(whitaker="w", target="t", limit=LIMIT)


def test_a_score_within_the_stated_limit_is_rejected(
    gate: typ.Callable[..., list[bool]],
) -> None:
    """A diagnostic whose score is within its own limit proves nothing.

    This is the shape a description-only edit to the lint would produce: it
    reports, but nothing exceeded anything.
    """
    gate(finished(1, "error: `over_limit` has a cognitive complexity of 9 (limit 9).\n"))
    with pytest.raises(GateVerificationError, match="within the stated limit"):
        reject_over_limit(whitaker="w", target="t", limit=LIMIT)


def test_a_stated_limit_that_differs_from_the_configuration_is_rejected(
    gate: typ.Callable[..., list[bool]],
) -> None:
    """The gate must score at the repository's threshold, not its own.

    A run whose stated limit disagrees with `dylint.toml` is grading a
    different contract from the one the workspace declares.
    """
    gate(finished(1, "error: `over_limit` has a cognitive complexity of 13 (limit 12).\n"))
    with pytest.raises(GateVerificationError, match="dylint.toml sets"):
        reject_over_limit(whitaker="w", target="t", limit=LIMIT)


def test_a_diagnostic_that_names_no_over_limit_example_is_rejected(
    gate: typ.Callable[..., list[bool]],
) -> None:
    """The reported function must be the one the probe made over-limit."""
    gate(
        finished(
            1,
            "error: `other` has a cognitive complexity of 11 (limit 9).\n",
        )
    )
    with pytest.raises(GateVerificationError, match="names no 'over_limit'"):
        reject_over_limit(whitaker="w", target="t", limit=LIMIT)


def test_a_diagnostic_that_names_the_in_limit_example_is_rejected(
    gate: typ.Callable[..., list[bool]],
) -> None:
    """If the in-limit example is reported too, the probe is not isolating anything."""
    gate(
        finished(
            1,
            OVER_LIMIT_DIAGNOSTIC
            + "error: `in_limit` has a cognitive complexity of 10 (limit 9).\n",
        )
    )
    with pytest.raises(GateVerificationError, match="names the in-limit example"):
        reject_over_limit(whitaker="w", target="t", limit=LIMIT)


def test_the_over_limit_score_is_returned(
    gate: typ.Callable[..., list[bool]],
) -> None:
    """The genuine diagnostic yields its score, which `verify` reports."""
    calls = gate(finished(1, OVER_LIMIT_DIAGNOSTIC))
    assert reject_over_limit(whitaker="w", target="t", limit=LIMIT) == 11
    assert calls == [True], f"the over-limit run enables the feature: {calls}"


def test_verify_reports_both_directions(
    gate: typ.Callable[..., list[bool]],
) -> None:
    """The happy path names the evidence for each direction, at the shared limit."""
    gate(finished(0), finished(1, OVER_LIMIT_DIAGNOSTIC))
    lines = verify(whitaker="w", target="t")
    assert lines == [
        f"in-limit example accepted at limit {LIMIT}",
        f"over-limit example reported at 11 (limit {LIMIT})",
    ], lines


def test_a_hung_gate_run_is_bounded_and_cleaned_up(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A probe that outlives its deadline fails, and its group is signalled.

    The boundary is replaced wholesale rather than patched attribute by
    attribute: `Popen` and `TimeoutExpired` are read from the same module, and
    a half-replaced namespace would test something the script never does.
    """
    cleaned: list[str] = []

    class Hung:
        """A probe whose `communicate` never returns within its deadline."""

        returncode = -9
        pid = 4242

        def communicate(self, timeout: int | None = None):
            """Raise the timeout the real boundary raises.

            Parameters
            ----------
            timeout : int or None
                Unused; the fake always times out.

            Raises
            ------
            subprocess.TimeoutExpired
                Always.
            """
            raise subprocess.TimeoutExpired(["whitaker"], timeout)

        def kill(self) -> None:
            """Record nothing; the fake reports through `cleaned` instead."""

    def fake_popen(*args: object, **kwargs: object) -> Hung:
        """Return a probe that hangs.

        Parameters
        ----------
        *args : object
            Ignored.
        **kwargs : object
            Ignored.

        Returns
        -------
        Hung
            The hung probe.
        """
        return Hung()

    stub = types.SimpleNamespace(
        Popen=fake_popen,
        PIPE=subprocess.PIPE,
        TimeoutExpired=subprocess.TimeoutExpired,
        CompletedProcess=subprocess.CompletedProcess,
    )
    monkeypatch.setattr("verify_windows_complexity_gate.subprocess", stub)
    monkeypatch.setattr(
        "verify_windows_complexity_gate.terminate_group",
        lambda process, group: cleaned.append("terminate"),
    )
    monkeypatch.setattr(
        "verify_windows_complexity_gate.drain",
        lambda process: cleaned.append("drain"),
    )
    with pytest.raises(GateVerificationError, match="did not finish within"):
        run_gate(whitaker="whitaker", target="t", over_limit=False)
    assert cleaned == ["terminate", "drain"], (
        f"the probe's group must be stopped and drained: {cleaned}"
    )