"""Direct tests for the verifier's cleanup and launch-failure internals.

The launch module's tests observe `run_gate` through a replaced boundary,
which proves the command and the policy but not the cleanup that runs when a
probe misbehaves. These tests call the helpers themselves: `terminate_group`
must escalate from SIGTERM to SIGKILL only while the group is alive, `drain`
must bound its retry and kill a process whose pipes stay open, and `run_gate`
must stop the group and drain it on both a timeout and a `KeyboardInterrupt`,
and report an unstartable launcher as `GateVerificationError`.

The signals, the clock and the process are all doubles, so no real signal
reaches this machine and no test waits on a wall clock.
"""

from __future__ import annotations

import pathlib
import signal
import subprocess
import sys
import typing as typ

import pytest

SCRIPT_DIRECTORY: typ.Final[pathlib.Path] = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPT_DIRECTORY) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIRECTORY))

# The script directory is not a package, so the import follows the path
# insertion above; E402 is expected here and nowhere else.
import verify_windows_complexity_gate as verifier  # noqa: E402


class _Process:
    """A process double that records the signals it is sent."""

    def __init__(self) -> None:
        """Start a process double that has received no signals."""
        self.killed = 0
        self.pid = 4321

    def kill(self) -> None:
        """Record one `kill` call."""
        self.killed += 1


def _signals(
    monkeypatch: pytest.MonkeyPatch, *, alive_for: int
) -> list[int]:
    """Replace the group signal helpers and return the recorded signals.

    The group reports alive for the first *alive_for* polls, then gone, so a
    test can drive either side of the grace period without sleeping.

    Parameters
    ----------
    monkeypatch : pytest.MonkeyPatch
        The pytest patch handle.
    alive_for : int
        How many liveness checks answer "alive" before the group is gone.

    Returns
    -------
    list of int
        The signals sent, in order, appended as `terminate_group` sends them.
    """
    sent: list[int] = []
    remaining = {"polls": alive_for}
    clock = {"now": 0.0}
    monkeypatch.setattr(
        verifier, "_signal_group", lambda group, number: sent.append(number)
    )

    def alive(group: int) -> bool:
        """Report the group alive while the poll budget remains."""
        if remaining["polls"] <= 0:
            return False
        remaining["polls"] -= 1
        return True

    def monotonic() -> float:
        """Advance the clock by one poll interval on every read."""
        clock["now"] += verifier.GROUP_POLL_SECONDS
        return clock["now"]

    monkeypatch.setattr(verifier, "_group_alive", alive)
    monkeypatch.setattr(verifier.time, "monotonic", monotonic)
    monkeypatch.setattr(verifier.time, "sleep", lambda seconds: None)
    return sent


def test_terminate_group_escalates_while_the_group_lives(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """SIGTERM first, then SIGKILL once the grace period passes still alive."""
    sent = _signals(monkeypatch, alive_for=10_000)
    verifier.terminate_group(_Process(), 99)  # type: ignore[arg-type]
    assert sent[0] == signal.SIGTERM, f"the first signal must be SIGTERM: {sent}"
    assert sent[-1] == signal.SIGKILL, f"a live group must be killed: {sent}"


def test_terminate_group_stops_at_sigterm_when_the_group_exits(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A cooperative group is not killed: SIGTERM alone ends it."""
    sent = _signals(monkeypatch, alive_for=0)
    verifier.terminate_group(_Process(), 99)  # type: ignore[arg-type]
    assert sent == [signal.SIGTERM], f"only SIGTERM may be sent: {sent}"


def test_terminate_group_kills_a_bare_process_when_there_is_no_group() -> None:
    """On a host without process groups, the launcher itself is killed."""
    process = _Process()
    verifier.terminate_group(process, None)  # type: ignore[arg-type]
    assert process.killed == 1, "a group-less probe must be killed directly"


def test_drain_kills_a_process_whose_pipes_stay_open(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """The first timeout kills the process; the second returns.

    A descendant may hold the pipe open after the leader is gone, and an
    unbounded read would wait for it. `drain` is bounded and kills on the
    first timeout so the second read returns.
    """
    attempts = {"count": 0}

    class Stubborn:
        """A process whose communicate times out once, then returns."""

        killed = 0

        def communicate(self, timeout: int | None = None) -> tuple[str, str]:
            """Time out on the first call and succeed on the second."""
            attempts["count"] += 1
            if attempts["count"] == 1:
                raise subprocess.TimeoutExpired(["whitaker"], timeout)
            return ("", "")

        def kill(self) -> None:
            """Record the kill the first timeout triggers."""
            self.killed += 1

    process = Stubborn()
    verifier.drain(process)  # type: ignore[arg-type]
    assert attempts["count"] == 2, f"drain must retry once: {attempts}"
    assert process.killed == 1, "the first timeout must kill the process"


def test_run_gate_stops_the_group_on_interrupt(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Ctrl+C must stop the group and drain it, then propagate."""
    cleaned: list[str] = []

    class Interrupted:
        """A probe whose `communicate` raises `KeyboardInterrupt`."""

        returncode = -2
        pid = 1234

        def communicate(self, timeout: int | None = None) -> tuple[str, str]:
            """Raise the interrupt the user's terminal delivers."""
            raise KeyboardInterrupt

    def fake_popen(*args: object, **kwargs: object) -> Interrupted:
        """Return the interrupted probe."""
        return Interrupted()

    stub = typ.cast(
        "typ.Any",
        type(
            "subprocess",
            (),
            {
                "Popen": staticmethod(fake_popen),
                "PIPE": subprocess.PIPE,
                "TimeoutExpired": subprocess.TimeoutExpired,
                "CompletedProcess": subprocess.CompletedProcess,
            },
        ),
    )
    monkeypatch.setattr(verifier, "subprocess", stub)
    monkeypatch.setattr(
        verifier, "terminate_group", lambda p, g: cleaned.append("terminate")
    )
    monkeypatch.setattr(verifier, "drain", lambda p: cleaned.append("drain"))
    with pytest.raises(KeyboardInterrupt):
        verifier.run_gate(whitaker="whitaker", target="t", over_limit=False)
    assert cleaned == ["terminate", "drain"], f"the group must be cleaned: {cleaned}"


def test_run_gate_reports_an_unstartable_launcher(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A launcher that cannot be started is a gate failure, not a traceback."""

    def refuse(*args: object, **kwargs: object) -> typ.Never:
        """Raise the `OSError` a missing executable produces."""
        raise FileNotFoundError("no such launcher")

    stub = typ.cast(
        "typ.Any",
        type(
            "subprocess",
            (),
            {
                "Popen": staticmethod(refuse),
                "PIPE": subprocess.PIPE,
                "TimeoutExpired": subprocess.TimeoutExpired,
                "CompletedProcess": subprocess.CompletedProcess,
            },
        ),
    )
    monkeypatch.setattr(verifier, "subprocess", stub)
    with pytest.raises(verifier.GateVerificationError, match="could not run"):
        verifier.run_gate(whitaker="whitaker", target="t", over_limit=False)
