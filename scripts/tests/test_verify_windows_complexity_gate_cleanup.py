"""Direct tests for the verifier's cleanup and launch-failure internals.

The launch module's tests observe `run_gate` through a supplied process
control, which proves the command and the policy but not the cleanup that runs
when a probe misbehaves. These tests call the helpers themselves: `terminate_group`
must escalate from SIGTERM to SIGKILL only while the group is alive, `drain`
must bound its retry and kill a process whose pipes stay open, and `run_gate`
must stop the group and drain it on both a timeout and a `KeyboardInterrupt`,
and report an unstartable launcher as `GateVerificationError`.

The signal, liveness and clock seams are supplied through
:class:`ProcessControl`, so no test waits on a wall clock. POSIX hosts also get
tests that drive the real `terminate_group`, `_group_alive` and `_signal_group`
against a real sleeping child, because a seam that is only ever replaced proves
nothing about the implementation behind it.
"""

from __future__ import annotations

import os
import pathlib
import signal
import subprocess
import sys
import time
import typing as typ

import pytest

SCRIPT_DIRECTORY: typ.Final[pathlib.Path] = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPT_DIRECTORY) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIRECTORY))

# The script directory is not a package, so the import follows the path
# insertion above; E402 is expected here and nowhere else.
import windows_complexity_probe as probe_module  # noqa: E402

#: On POSIX hosts the real-process tests can drive real signals and groups;
#: elsewhere they skip rather than assume a signal model the host lacks.
IS_POSIX: typ.Final[bool] = os.name != "nt"


class _Process:
    """A process double that records the signals it is sent."""

    def __init__(self) -> None:
        """Start a process double that has received no signals."""
        self.killed = 0
        self.pid = 4321

    def poll(self) -> int | None:
        """Report that the process is still running."""
        return None

    def kill(self) -> None:
        """Record one `kill` call."""
        self.killed += 1


def _unused_popen(
    *args: object, **kwargs: object
) -> subprocess.Popen[str]:
    """Fail if a test's control reaches the unneeded `popen` seam."""
    raise AssertionError("this control must not start a process")


def _signals(
    *, alive_for: int
) -> tuple[list[int], probe_module.ProcessControl]:
    """Return recorded signals and a control whose group reports alive.

    The group reports alive for the first *alive_for* polls, then gone, so a
    test can drive either side of the grace period without sleeping. The clock
    advances by one poll interval on every read.

    Parameters
    ----------
    alive_for : int
        How many liveness checks answer "alive" before the group is gone.

    Returns
    -------
    tuple of list and ProcessControl
        The signals sent, in order, appended as `terminate_group` sends them,
        and the control that drives it.
    """
    sent: list[int] = []
    remaining = {"polls": alive_for}
    clock = {"now": 0.0}

    def signal_group(group: int, number: int) -> None:
        """Record one signal."""
        sent.append(number)

    def alive(group: int) -> bool:
        """Report the group alive while the poll budget remains."""
        if remaining["polls"] <= 0:
            return False
        remaining["polls"] -= 1
        return True

    def monotonic() -> float:
        """Advance the clock by one poll interval on every read."""
        clock["now"] += 0.5
        return clock["now"]

    control = probe_module.ProcessControl(
        popen=typ.cast("typ.Any", _unused_popen),
        signal_group=signal_group,
        group_alive=alive,
        monotonic=monotonic,
        sleep=lambda seconds: None,
        grace_seconds=30.0,
        poll_seconds=0.5,
    )
    return sent, control


@pytest.mark.skipif(
    not hasattr(signal, "SIGKILL"), reason="SIGKILL is Unix-only"
)
def test_terminate_group_escalates_while_the_group_lives() -> None:
    """SIGTERM first, then SIGKILL once the grace period passes still alive."""
    sent, control = _signals(alive_for=10_000)
    probe_module.terminate_group(_Process(), 99, control=control)  # type: ignore[arg-type]
    assert sent[0] == signal.SIGTERM, f"the first signal must be SIGTERM: {sent}"
    assert sent[-1] == signal.SIGKILL, f"a live group must be killed: {sent}"


def test_terminate_group_stops_at_sigterm_when_the_group_exits() -> None:
    """A cooperative group is not killed: SIGTERM alone ends it."""
    sent, control = _signals(alive_for=0)
    probe_module.terminate_group(_Process(), 99, control=control)  # type: ignore[arg-type]
    assert sent == [signal.SIGTERM], f"only SIGTERM may be sent: {sent}"


def test_terminate_group_kills_a_bare_process_when_there_is_no_group() -> None:
    """On a host without process groups, the launcher itself is killed."""
    process = _Process()
    _, control = _signals(alive_for=0)
    probe_module.terminate_group(process, None, control=control)  # type: ignore[arg-type]
    assert process.killed == 1, "a group-less probe must be killed directly"


def test_drain_kills_a_process_whose_pipes_stay_open() -> None:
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
    _, control = _signals(alive_for=0)
    probe_module.drain(process, control=control)  # type: ignore[arg-type]
    assert attempts["count"] == 2, f"drain must retry once: {attempts}"
    assert process.killed == 1, "the first timeout must kill the process"


def test_run_gate_stops_the_group_on_interrupt() -> None:
    """Ctrl+C must stop the group and drain it, then propagate.

    The probe raises `KeyboardInterrupt` from its first `communicate` and
    succeeds on the drain call. The control records the group signal, so the
    test observes the real cleanup path rather than a replaced cleanup.
    """
    sent: list[int] = []
    calls = {"communicate": 0}

    class Interrupted:
        """A probe interrupted on its first communicate, then reaped."""

        returncode = -2
        pid = 1234

        def communicate(self, timeout: int | None = None) -> tuple[str, str]:
            """Raise the interrupt once, then return empty streams."""
            calls["communicate"] += 1
            if calls["communicate"] == 1:
                raise KeyboardInterrupt
            return ("", "")

        def poll(self) -> int | None:
            """Report the probe still present for the liveness poll."""
            return None

        def kill(self) -> None:
            """Do nothing; the control records cleanup through the signal."""

    control = probe_module.ProcessControl(
        popen=typ.cast("typ.Any", lambda *args, **kwargs: Interrupted()),
        signal_group=lambda group, number: sent.append(number),
        group_alive=lambda group: False,
        monotonic=lambda: 0.0,
        sleep=lambda seconds: None,
    )
    with pytest.raises(KeyboardInterrupt):
        probe_module.run_gate(
            probe_module.ProbeRequest(whitaker="whitaker", target="t", over_limit=False),
            environment={},
            control=control,
        )
    assert calls["communicate"] == 2, (
        f"the interrupted probe must be drained: {calls}"
    )
    if IS_POSIX:
        assert sent == [signal.SIGTERM], f"the group must be stopped: {sent}"


def test_run_gate_reports_an_unstartable_launcher() -> None:
    """A launcher that cannot be started is a gate failure, not a traceback."""

    def refuse(*args: object, **kwargs: object) -> typ.Never:
        """Raise the `OSError` a missing executable produces."""
        raise FileNotFoundError("no such launcher")

    control = probe_module.ProcessControl(
        popen=typ.cast("typ.Any", refuse),
        signal_group=lambda group, number: None,
        group_alive=lambda group: False,
    )
    with pytest.raises(probe_module.GateVerificationError, match="could not run"):
        probe_module.run_gate(
            probe_module.ProbeRequest(whitaker="whitaker", target="t", over_limit=False),
            environment={},
            control=control,
        )


@pytest.mark.skipif(not IS_POSIX, reason="process groups are POSIX-only")
def test_terminate_group_stops_a_real_sleeping_child() -> None:
    """The real signal, liveness and timing code stops a real process group.

    Every other test here replaces the signal seams, so this one drives the
    implementation behind them: a real child leading its own session is shown
    alive, signalled, reaped, and the kernel is polled directly until the
    group is gone rather than trusting `_group_alive` alone.
    """
    child = subprocess.Popen(["sleep", "60"], start_new_session=True)
    try:
        assert probe_module._group_alive(child.pid) is True, (
            "a live session leader must be reported alive"
        )
        probe_module.terminate_group(child, child.pid, control=_real_control())
        reaped = child.wait(timeout=10)
        assert reaped is not None, "the child must have exited"
        _wait_until_group_gone(child.pid)
        assert probe_module._group_alive(child.pid) is False, (
            "the group must report gone after termination"
        )
    finally:
        _force_kill(child)


@pytest.mark.skipif(not IS_POSIX, reason="process groups are POSIX-only")
def test_signal_helpers_ignore_a_missing_group() -> None:
    """`_signal_group` and `_group_alive` handle a group that does not exist.

    A process group id that was never created raises `ProcessLookupError` from
    the kernel; `_signal_group` must ignore it and `_group_alive` must report
    the group as gone rather than propagate the exception.
    """
    missing = 2_000_000_000
    probe_module._signal_group(missing, signal.SIGTERM)
    assert probe_module._group_alive(missing) is False, (
        "a nonexistent group must not be reported alive"
    )


def _real_control() -> probe_module.ProcessControl:
    """Return the real host control seams for one bounded termination."""
    return probe_module.ProcessControl(
        popen=subprocess.Popen,
        signal_group=probe_module._signal_group,
        group_alive=probe_module._group_alive,
        monotonic=time.monotonic,
        sleep=time.sleep,
        grace_seconds=5.0,
        poll_seconds=0.05,
    )


def _wait_until_group_gone(group: int, timeout: float = 10.0) -> None:
    """Wait until the kernel reports *group* gone, bounded by *timeout*.

    This probes with `os.killpg` directly rather than `_group_alive`, so a
    broken liveness helper cannot hide a surviving process group.

    Parameters
    ----------
    group : int
        The process group to poll.
    timeout : float
        Seconds to keep polling before failing.

    Raises
    ------
    AssertionError
        If the group is still alive at the deadline.
    """
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        try:
            os.killpg(group, 0)
        except ProcessLookupError:
            return
        time.sleep(0.05)
    raise AssertionError(f"process group {group} was still alive after {timeout}s")


def _force_kill(child: subprocess.Popen[bytes]) -> None:
    """Kill *child*'s group if the test failed before the polite stop worked.

    Parameters
    ----------
    child : subprocess.Popen
        The real child this test started.
    """
    try:
        os.killpg(child.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    child.wait(timeout=10)
