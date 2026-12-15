"""The process boundary the Windows complexity self-test launches through.

`verify_windows_complexity_gate.run_gate` starts the lint as a child process
under a deadline, with a process group of its own and a strict warning
policy. None of that is visible from the verifier's refusals: those are tested
from scripted results, and a launcher that dropped `--target`, or inherited a
`CARGO_ENCODED_RUSTFLAGS` that outranks its own, would still satisfy every
one of them.

These tests observe the launch itself. They sit apart from the refusal cases
because they replace the whole `subprocess` boundary, which is machinery the
refusal cases never touch.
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


def test_the_gate_environment_applies_the_strict_policy(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """The probe's build carries `-D warnings`, and nothing may displace it.

    `CARGO_ENCODED_RUSTFLAGS` outranks `RUSTFLAGS` and an empty value wins as
    well, so leaving an inherited one in place would let the over-limit
    example merely warn. Everything else in the environment is kept, because
    the launcher resolves the installer, the toolchain and the cache through
    it.
    """
    monkeypatch.setenv("RUSTFLAGS", "-Cdebuginfo=0")
    monkeypatch.setenv("CARGO_ENCODED_RUSTFLAGS", "-Cdebuginfo=0")
    monkeypatch.setenv("ORTHO_SENTINEL", "kept")
    environment = gate_environment()
    assert environment["RUSTFLAGS"] == EXPECTED_RUSTFLAGS, environment["RUSTFLAGS"]
    assert "CARGO_ENCODED_RUSTFLAGS" not in environment, "the encoded value displaces RUSTFLAGS"
    assert environment["ORTHO_SENTINEL"] == "kept", "the caller's environment must survive"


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
    assert over == [*base, "--features", "over_limit"], f"the over-limit launch is {over}"


def test_run_gate_hands_the_probe_its_command_and_policy(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """`run_gate` launches exactly the gate command, under the strict policy.

    The hung-probe test replaces the whole subprocess boundary, so nothing
    else observes what `run_gate` actually passes. A recording launcher is the
    only place the argv and the environment are both visible.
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

    monkeypatch.setattr(
        "verify_windows_complexity_gate.subprocess",
        types.SimpleNamespace(
            Popen=fake_popen,
            PIPE=subprocess.PIPE,
            TimeoutExpired=subprocess.TimeoutExpired,
            CompletedProcess=subprocess.CompletedProcess,
        ),
    )
    result = run_gate(whitaker="whitaker", target="t", over_limit=True)
    expected = gate_command(whitaker="whitaker", target="t", over_limit=True)
    assert recorded["argv"] == expected, f"launched {recorded['argv']}, not {expected}"
    environment = typ.cast("dict[str, str]", recorded["env"])
    assert environment["RUSTFLAGS"] == EXPECTED_RUSTFLAGS, environment["RUSTFLAGS"]
    assert "CARGO_ENCODED_RUSTFLAGS" not in environment, "the encoded value must not reach the probe"
    assert result.returncode == 0, f"the probe exited {result.returncode}"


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

        def communicate(self, timeout: int | None = None) -> typ.Never:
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
