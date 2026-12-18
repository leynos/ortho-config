"""The process boundary the Windows complexity self-test launches through.

`windows_complexity_probe.run_gate` starts the lint as a child process under
a deadline, with a process group of its own and a strict warning policy. None
of that is visible from the verifier's refusals: those are tested from scripted
results, and a launcher that dropped `--target`, or inherited a
`CARGO_ENCODED_RUSTFLAGS` that outranks its own, would still satisfy every one
of them.

These tests observe the launch itself. They inject a :class:`ProcessControl`
and an environment mapping rather than replacing module attributes, so the
test sees exactly what `run_gate` passes to its seams.
"""

from __future__ import annotations

import os
import pathlib
import signal
import subprocess
import sys
import typing as typ

import pytest

SCRIPT_DIRECTORY: pathlib.Path = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPT_DIRECTORY) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIRECTORY))

# The script directory is not a package, so the import follows the path
# insertion above; E402 is expected here and nowhere else.
from windows_complexity_probe import (  # noqa: E402
    GateVerificationError,
    ProcessControl,
    ProbeRequest,
    gate_command,
    gate_environment,
    run_gate,
)

#: The warning policy the probe must carry, written out rather than imported.
#: Comparing against the module's own constant would still pass if that
#: constant stopped meaning `-D warnings`, which is the property at stake.
EXPECTED_RUSTFLAGS: typ.Final[str] = "-D warnings"

#: The probe crate's manifest, which every launch must name.
PROBE_MANIFEST = (
    pathlib.Path(__file__).resolve().parents[2]
    / "tests"
    / "fixtures"
    / "windows_complexity_probe"
    / "Cargo.toml"
)


def test_the_gate_environment_applies_the_strict_policy() -> None:
    """The probe's build carries `-D warnings`, and nothing may displace it.

    `CARGO_ENCODED_RUSTFLAGS` outranks `RUSTFLAGS` and an empty value wins as
    well, so leaving an inherited one in place would let the over-limit
    example merely warn. Everything else in the environment is kept, because
    the launcher resolves the installer, the toolchain and the cache through
    it.
    """
    inherited = {
        "RUSTFLAGS": "-Cdebuginfo=0",
        "CARGO_ENCODED_RUSTFLAGS": "-Cdebuginfo=0",
        "ORTHO_SENTINEL": "kept",
    }
    environment = gate_environment(inherited)
    assert environment["RUSTFLAGS"] == EXPECTED_RUSTFLAGS, environment["RUSTFLAGS"]
    assert "CARGO_ENCODED_RUSTFLAGS" not in environment, (
        "the encoded value displaces RUSTFLAGS"
    )
    assert environment["ORTHO_SENTINEL"] == "kept", (
        "the caller's environment must survive"
    )
    assert inherited["RUSTFLAGS"] == "-Cdebuginfo=0", (
        "the caller's mapping must not be mutated"
    )


def test_the_gate_command_is_exact() -> None:
    """The probe's argv is asserted by value, not by its first two words.

    A prefix assertion accepts a command that lost `--target`, which is the
    one word that makes the check score Windows-only code at all.
    """
    base = [
        "whitaker",
        "--all",
        "--manifest-path",
        str(PROBE_MANIFEST),
        "--",
        "--all-targets",
        "--target",
        "x86_64-pc-windows-msvc",
    ]
    default = gate_command(
        whitaker="whitaker", target="x86_64-pc-windows-msvc", over_limit=False
    )
    assert default == base, f"the default launch is {default}"
    over = gate_command(
        whitaker="whitaker", target="x86_64-pc-windows-msvc", over_limit=True
    )
    assert over == [*base, "--features", "over_limit"], (
        f"the over-limit launch is {over}"
    )


def test_run_gate_hands_the_probe_its_command_and_policy() -> None:
    """`run_gate` launches exactly the gate command, under the strict policy.

    The hung-probe test replaces the process boundary, so nothing else
    observes what `run_gate` actually passes. A recording launcher is the only
    place the argv and the environment are both visible.
    """
    recorded: dict[str, object] = {}

    class Recorder:
        """A probe that exits at once and records how it was started."""

        returncode = 0
        pid = 4242

        def communicate(self, timeout: int | None = None) -> tuple[str, str]:
            """Return empty streams.

            Parameters
            ----------
            timeout : int or None
                Unused.

            Returns
            -------
            tuple of str
                Two empty streams.
            """
            return ("", "")

        def poll(self) -> int | None:
            """Report the probe still present."""
            return None

        def kill(self) -> None:
            """Do nothing, since the fake exits at once."""

    def fake_popen(argv: list[str], **kwargs: object) -> Recorder:
        """Record the launch and return the recorder.

        Parameters
        ----------
        argv : list of str
            The command line the gate built.
        **kwargs : object
            The launch options, including the environment.

        Returns
        -------
        Recorder
            The fake probe.
        """
        recorded["argv"] = argv
        recorded["env"] = kwargs.get("env")
        return Recorder()

    control = ProcessControl(
        popen=typ.cast("typ.Any", fake_popen),
        signal_group=lambda group, number: None,
        group_alive=lambda group: False,
    )
    result = run_gate(
        ProbeRequest(whitaker="whitaker", target="t", over_limit=True),
        environment={
            "ORTHO_SENTINEL": "kept",
            "RUSTFLAGS": "-Cdebuginfo=0",
            "CARGO_ENCODED_RUSTFLAGS": "-Cdebuginfo=0",
        },
        control=control,
    )
    expected = gate_command(whitaker="whitaker", target="t", over_limit=True)
    assert recorded["argv"] == expected, f"launched {recorded['argv']}, not {expected}"
    environment = typ.cast("dict[str, str]", recorded["env"])
    assert environment["RUSTFLAGS"] == EXPECTED_RUSTFLAGS, environment["RUSTFLAGS"]
    assert "CARGO_ENCODED_RUSTFLAGS" not in environment, (
        "the encoded value must not reach the probe"
    )
    assert environment["ORTHO_SENTINEL"] == "kept", (
        "the caller's environment must reach the probe"
    )
    assert result.returncode == 0, f"the probe exited {result.returncode}"


def test_a_hung_gate_run_is_bounded_and_cleaned_up() -> None:
    """A probe that outlives its deadline fails, and its group is signalled.

    The hung probe times out on its first `communicate` and returns on the
    second, so the drain is observed through a real second read. The control
    records the group signal, so termination on POSIX hosts is observed
    without replacing the cleanup helpers.
    """
    sent: list[int] = []
    calls = {"communicate": 0}

    class Hung:
        """A probe that times out once, then returns its streams."""

        returncode = -9
        pid = 4242
        killed = 0

        def communicate(self, timeout: int | None = None) -> tuple[str, str]:
            """Raise the timeout once, as the real boundary would."""
            calls["communicate"] += 1
            if calls["communicate"] == 1:
                raise subprocess.TimeoutExpired(["whitaker"], timeout or 0)
            return ("", "")

        def poll(self) -> int | None:
            """Report the probe still present for the liveness poll."""
            return None

        def kill(self) -> None:
            """Record the direct kill a group-less host uses."""
            self.killed += 1

    control = ProcessControl(
        popen=typ.cast("typ.Any", lambda *args, **kwargs: Hung()),
        signal_group=lambda group, number: sent.append(number),
        group_alive=lambda group: False,
        monotonic=lambda: 0.0,
        sleep=lambda seconds: None,
    )
    with pytest.raises(GateVerificationError, match="did not finish within"):
        run_gate(
            ProbeRequest(whitaker="whitaker", target="t", over_limit=False),
            environment={},
            control=control,
        )
    assert calls["communicate"] == 2, (
        f"the hung probe must be drained after termination: {calls}"
    )
    if os.name != "nt":
        assert sent == [signal.SIGTERM], f"the group must be sent SIGTERM: {sent}"


def test_a_host_without_process_groups_kills_only_the_launcher() -> None:
    """A Windows-like host kills the child directly and signals no group."""
    sent: list[int] = []
    killed: list[int] = []

    class Hung:
        """A probe that times out once, then returns its streams."""

        returncode = -9
        pid = 2555

        def communicate(self, timeout: int | None = None) -> tuple[str, str]:
            """Time out on the first read and return on the second."""
            if not killed:
                raise subprocess.TimeoutExpired(["whitaker"], timeout or 0)
            return ("", "")

        def poll(self) -> int | None:
            """Report the probe still present."""
            return None

        def kill(self) -> None:
            """Record the direct kill a group-less host uses."""
            killed.append(self.pid)

    control = ProcessControl(
        popen=typ.cast("typ.Any", lambda *args, **kwargs: Hung()),
        signal_group=lambda group, number: sent.append(number),
        group_alive=lambda group: False,
        monotonic=lambda: 0.0,
        sleep=lambda seconds: None,
        uses_process_groups=False,
        platform="nt",
    )
    with pytest.raises(GateVerificationError, match="did not finish within"):
        run_gate(
            ProbeRequest(whitaker="whitaker", target="t", over_limit=False),
            environment={},
            control=control,
        )
    assert killed == [2555], f"the launcher must be killed directly: {killed}"
    assert sent == [], f"a host without process groups must send no group signal: {sent}"
