"""Process boundary for the Windows complexity self-test.

``make lint-whitaker-windows`` is only evidence if it can still report
something. The probe crate under ``tests/fixtures/windows_complexity_probe``
makes that observable: the default build must pass and the ``over_limit``
feature must fail with a complexity diagnostic.

This module owns the process boundary that runs the probe. Every ambient
dependency — the process launcher, signal sender, liveness probe, clock and
environment mapping — is injected explicitly through
:class:`ProcessControl` and :func:`gate_environment`, with the host values
bound by :func:`host_probe` at the CLI boundary.
"""

from __future__ import annotations

import os
import pathlib
import signal
import subprocess  # noqa: S404 - the gate is an external command, the subject.
import time
import typing as typ
from dataclasses import dataclass

from windows_gate_support import split_launcher

#: The repository root, from this file's location under `scripts/`.
REPOSITORY_ROOT: typ.Final[pathlib.Path] = pathlib.Path(__file__).resolve().parents[1]

#: The probe crate, relative to the repository root.
PROBE_DIRECTORY: typ.Final[pathlib.Path] = (
    REPOSITORY_ROOT / "tests" / "fixtures" / "windows_complexity_probe"
)

#: The warning policy the Makefile's `STRICT_RUSTFLAGS` states, which is what
#: turns the lint's `warn` default into a gate.
STRICT_RUSTFLAGS: typ.Final[str] = "-D warnings"

#: One probe invocation's ceiling. The crate has no dependencies of its own
#: beyond the standard library, so the only slow part is the first build of
#: the target's `std`, which the job's own ceiling already accommodates.
INVOCATION_DEADLINE_SECONDS: typ.Final[int] = 1800

#: How long a terminated probe's process group has to exit before it is
#: killed. A compiler that ignores the first signal still releases its locks
#: when it dies.
TERMINATION_GRACE_SECONDS: typ.Final[int] = 30

#: How often the group is tested while the grace period runs. Short enough
#: that a cooperative launcher is noticed promptly, long enough to cost
#: nothing.
GROUP_POLL_SECONDS: typ.Final[float] = 0.5


class GateVerificationError(RuntimeError):
    """Raised when the probe shows the gate behaving other than specified."""


#: Runs the probe once and returns its finished process.
Probe = typ.Callable[..., subprocess.CompletedProcess[str]]


@dataclass(frozen=True)
class ProcessControl:
    """The process, signal and clock seams one probe run touches.

    Attributes
    ----------
    popen : callable
        Starts the probe process, matching :class:`subprocess.Popen`.
    signal_group : callable
        Sends a signal number to a process group.
    group_alive : callable
        Reports whether any member of a process group still runs.
    monotonic : callable
        Returns a monotonic clock reading.
    sleep : callable
        Waits between group liveness polls.
    grace_seconds : float
        How long the group has to exit after the polite signal.
    poll_seconds : float
        How often the group is tested during the grace period.
    uses_process_groups : bool
        Whether the host has POSIX process groups that can be signalled as a
        unit. ``False`` means only the launcher process itself is stopped.
    platform : str
        The host platform name, as ``os.name`` reports it, used to parse the
        launcher the way that host's shell would.
    """

    popen: typ.Callable[..., subprocess.Popen[str]]
    signal_group: typ.Callable[[int, int], None]
    group_alive: typ.Callable[[int], bool]
    monotonic: typ.Callable[[], float] = time.monotonic
    sleep: typ.Callable[[float], None] = time.sleep
    grace_seconds: float = TERMINATION_GRACE_SECONDS
    poll_seconds: float = GROUP_POLL_SECONDS
    uses_process_groups: bool = True
    platform: str = "posix"


def gate_command(
    *, whitaker: str, target: str, over_limit: bool, platform: str = "posix"
) -> list[str]:
    """Return the `whitaker` arguments that score the probe crate.

    Parameters
    ----------
    whitaker : str
        The Whitaker launcher to run.
    target : str
        The target triple to check at.
    over_limit : bool
        Whether to enable the probe's over-limit example.
    platform : str
        The host platform name, as ``os.name`` reports it.

    Returns
    -------
    list of str
        The complete command line.

    Examples
    --------
    >>> gate_command(whitaker="whitaker", target="x86_64-pc-windows-msvc",
    ...              over_limit=False)[:2]
    ['whitaker', '--all']
    >>> gate_command(whitaker="env whitaker", target="t", over_limit=False)[:3]
    ['env', 'whitaker', '--all']
    >>> "--features" in gate_command(whitaker="w", target="t", over_limit=True)
    True
    >>> gate_command(
    ...     whitaker="bash -c '\\"whitaker\\" \\"$@\\"' --",
    ...     target="t",
    ...     over_limit=False,
    ... )[:3]
    ['bash', '-c', '"whitaker" "$@"']
    """
    command = [
        *split_launcher(whitaker, platform=platform),
        "--all",
        "--manifest-path",
        str(PROBE_DIRECTORY / "Cargo.toml"),
        "--",
        "--all-targets",
        "--target",
        target,
    ]
    if over_limit:
        command += ["--features", "over_limit"]
    return command


def gate_environment(environment: typ.Mapping[str, str]) -> dict[str, str]:
    """Return the environment that gives the gate the Makefile's warning policy.

    The caller's environment is kept: the launcher resolves the installer, the
    toolchain and the package cache through it, and dropping any of them would
    make the probe fail for a reason that is not the gate's.

    `CARGO_ENCODED_RUSTFLAGS` is removed rather than left alone. Cargo reads it
    in preference to `RUSTFLAGS`, and an empty value wins as well, so an
    inherited one would displace the warning policy this probe exists to apply
    and the over-limit example would merely warn. The Makefile un-exports the
    same variable for the same reason.

    Parameters
    ----------
    environment : mapping
        The caller's environment to derive the probe's from.

    Returns
    -------
    dict of str to str
        The supplied environment with `RUSTFLAGS` replaced and
        `CARGO_ENCODED_RUSTFLAGS` removed.
    """
    derived = dict(environment)
    derived["RUSTFLAGS"] = STRICT_RUSTFLAGS
    derived.pop("CARGO_ENCODED_RUSTFLAGS", None)
    return derived


def signal_group(group: int, number: int) -> None:
    """Send *number* to *group*, ignoring a group that has already gone.

    Parameters
    ----------
    group : int
        The process group to signal.
    number : int
        The signal number to send.
    """
    try:
        os.killpg(group, number)
    except ProcessLookupError:
        return


def group_alive(group: int) -> bool:
    """Report whether any member of *group* is still running.

    Signal zero tests for existence without changing anything, and it covers
    the case `process.wait` cannot: the launcher may have exited while a
    descendant it started still runs.

    Parameters
    ----------
    group : int
        The process group to test.

    Returns
    -------
    bool
        Whether the group still has a member.
    """
    try:
        os.killpg(group, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def terminate_group(
    process: subprocess.Popen[str],
    group: int | None,
    *,
    control: ProcessControl,
) -> None:
    """Stop one probe process and every descendant it started.

    `subprocess` signals only the process it spawned. A launcher such as
    `cargo dylint` starts compilers of its own, and those would keep their
    build locks after this script reported failure, which on a shared host is
    worse than the failure. The probe is therefore started in a session of its
    own, and the whole session is signalled here: politely first, then
    forcibly once the grace period has passed with members still alive. The
    direct child is reaped while polling so that a launcher that dies on the
    polite signal does not leave a zombie keeping its group alive. The grace
    period is measured against the group rather than the launcher, because
    the launcher exiting does not mean its descendants have. On Windows the
    session concept does not exist, and the launcher is simply killed.

    Parameters
    ----------
    process : subprocess.Popen
        The probe to stop.
    group : int or None
        The process group to signal, or ``None`` on Windows.
    control : ProcessControl
        The signal and clock seams to drive the termination with.
    """
    if group is None:
        process.kill()
        return
    control.signal_group(group, signal.SIGTERM)
    deadline = control.monotonic() + control.grace_seconds
    while control.monotonic() < deadline:
        # Reap the direct child when it exits: a zombie still belongs to its
        # process group, so an unreaped launcher would keep the group alive
        # for the whole grace period after it had already stopped.
        process.poll()
        if not control.group_alive(group):
            return
        control.sleep(control.poll_seconds)
    control.signal_group(group, signal.SIGKILL)


def drain(process: subprocess.Popen[str], *, control: ProcessControl) -> None:
    """Reap *process* and read what its pipes still hold, for a bounded time.

    A descendant that outlived the group may still hold the pipe open, and an
    unbounded read would wait for it indefinitely. The read is therefore
    bounded, and a pipe that stays open is abandoned rather than blocking the
    failure report.

    Parameters
    ----------
    process : subprocess.Popen
        The probe whose pipes are drained.
    control : ProcessControl
        The clock and grace-period configuration for the bounded read.
    """
    for attempt in range(2):
        try:
            process.communicate(timeout=control.grace_seconds)
        except subprocess.TimeoutExpired:
            if attempt == 0:
                process.kill()
            continue
        return


@dataclass(frozen=True)
class ProbeRequest:
    """What one probe invocation runs, independent of the host it runs on.

    Attributes
    ----------
    whitaker : str
        The Whitaker launcher to run.
    target : str
        The target triple to check at.
    over_limit : bool
        Whether to enable the probe's over-limit example.
    """

    whitaker: str
    target: str
    over_limit: bool


def run_gate(
    request: ProbeRequest,
    *,
    environment: typ.Mapping[str, str],
    control: ProcessControl,
) -> subprocess.CompletedProcess[str]:
    """Run the gate over the probe crate and return the finished process.

    The deadline is per invocation, and each one compiles a single crate: a
    cold start pays for the target's dependency graph once, and the second
    invocation reuses it. A hung compiler therefore fails here rather than
    occupying a runner until the job's own ceiling.

    This is `subprocess` rather than `cuprum`, which the scripting standards
    otherwise require, because the two properties this probe needs are the
    two `cuprum` does not offer at the version the standards pin (0.1.0): a
    wall-clock deadline, and a process group that can be signalled as a unit
    so a launcher's compilers cannot outlive it and hold their build locks.
    `cuprum` 0.2.0b2 adds both, and this should move to it once that release
    is no longer a beta.

    Parameters
    ----------
    request : ProbeRequest
        The launcher, target and feature to run the probe with.
    environment : mapping
        The caller's environment to derive the probe's from.
    control : ProcessControl
        The process, signal and clock seams to run the probe with.

    Returns
    -------
    subprocess.CompletedProcess
        The finished process, with both streams captured.

    Raises
    ------
    GateVerificationError
        If the invocation outlives its deadline or cannot be started.
    """
    argv = gate_command(
        whitaker=request.whitaker,
        target=request.target,
        over_limit=request.over_limit,
        platform=control.platform,
    )
    try:
        process = control.popen(  # noqa: S603 - a fixed argv, no shell.
            argv,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            env=gate_environment(environment),
            start_new_session=True,
        )
    except OSError as error:
        raise GateVerificationError(f"could not run {request.whitaker!r}: {error}") from error
    # `start_new_session` makes the launcher the leader of its own group, so
    # its pid is the group id. Keeping it means the group can still be
    # signalled after the launcher itself has exited.
    group = process.pid if control.uses_process_groups else None
    try:
        stdout, stderr = process.communicate(timeout=INVOCATION_DEADLINE_SECONDS)
    except subprocess.TimeoutExpired as expired:
        terminate_group(process, group, control=control)
        drain(process, control=control)
        raise GateVerificationError(
            f"the {request.target} probe did not finish within "
            f"{INVOCATION_DEADLINE_SECONDS}s"
        ) from expired
    except KeyboardInterrupt:
        # Ctrl+C interrupts this process, not the session the probe leads.
        terminate_group(process, group, control=control)
        drain(process, control=control)
        raise
    return subprocess.CompletedProcess(argv, process.returncode, stdout, stderr)
