#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14"
# dependencies = ["cyclopts>=4"]
# ///
"""Prove the Windows-target complexity gate passes and fails as specified.

``make lint-whitaker-windows`` is only evidence if it can still report
something. The suite is a rolling release, so a revision can change what the
lint scores, and the command could also lose the flag that keeps Windows-only
items in the compilation without any commit here failing.

This check therefore runs the same command over
``tests/fixtures/windows_complexity_probe``, a crate whose every item is
``#[cfg(windows)]``:

- the default build carries only an in-limit example and must exit zero;
- the build with the crate's ``over_limit`` feature adds an example that
  scores one above the configured limit, and must exit non-zero naming that
  function.

The limit is read from the repository's ``dylint.toml`` rather than repeated
here, so the probe is scored at the same threshold the workspace gate uses.
Reading that configuration is a boundary concern: ``read_configuration``
converts a missing or unreadable file into :class:`GateVerificationError`, and
``verify`` receives the text it should score against as a parameter.

Run via ``make check-windows-complexity-gate``.
"""

from __future__ import annotations

import pathlib
import re
import typing as typ

import cyclopts

from windows_complexity_host import host_probe
from windows_complexity_probe import (
    GateVerificationError,
    Probe,
)

#: The file the threshold is configured in.
DYLINT_CONFIGURATION: typ.Final[pathlib.Path] = (
    pathlib.Path(__file__).resolve().parents[1] / "dylint.toml"
)

#: The function the over-limit build must be reported for.
OVER_LIMIT_FUNCTION: typ.Final[str] = "over_limit"

#: The function that must never be reported.
IN_LIMIT_FUNCTION: typ.Final[str] = "in_limit"

#: A diagnostic such as `has a cognitive complexity of 12 (limit 9)`.
COMPLEXITY_DIAGNOSTIC: typ.Final[re.Pattern[str]] = re.compile(
    r"has a cognitive complexity of (\d+) \(limit (\d+)\)"
)

#: The `max_complexity` assignment in `dylint.toml`.
THRESHOLD_SETTING: typ.Final[re.Pattern[str]] = re.compile(
    r"^\s*max_complexity\s*=\s*(\d+)\s*$", re.MULTILINE
)


def configured_limit(configuration: str) -> int:
    """Return the `max_complexity` the configuration sets.

    Parameters
    ----------
    configuration : str
        The text of a `dylint.toml`.

    Returns
    -------
    int
        The configured limit.

    Raises
    ------
    GateVerificationError
        If the file sets no limit, or sets more than one.

    Examples
    --------
    >>> configured_limit("[macro_aware_cognitive_complexity]\\nmax_complexity = 9\\n")
    9
    >>> configured_limit("[whitaker]\\nexperimental = []\\n")
    Traceback (most recent call last):
    ...
    windows_complexity_probe.GateVerificationError: no max_complexity setting
    """
    limits = THRESHOLD_SETTING.findall(configuration)
    if not limits:
        raise GateVerificationError("no max_complexity setting")
    if len(set(limits)) > 1:
        raise GateVerificationError(f"several max_complexity settings: {limits}")
    return int(limits[0])


def read_configuration(path: pathlib.Path | None = None) -> str:
    """Read the dylint configuration, reporting read failures as gate errors.

    Parameters
    ----------
    path : pathlib.Path or None
        The file to read; ``None`` reads the repository's ``dylint.toml``.

    Returns
    -------
    str
        The configuration text.

    Raises
    ------
    GateVerificationError
        If the file cannot be read.
    """
    target = DYLINT_CONFIGURATION if path is None else path
    try:
        return target.read_text(encoding="utf-8")
    except OSError as error:
        raise GateVerificationError(f"cannot read {target}: {error}") from error


def verify(
    *, whitaker: str, target: str, configuration: str, probe: Probe
) -> list[str]:
    """Check both directions and return the lines to report.

    Parameters
    ----------
    whitaker : str
        The Whitaker launcher to run.
    target : str
        The target triple to check at.
    configuration : str
        The text of the `dylint.toml` to read the limit from.
    probe : callable
        Runs one probe invocation and returns its finished process.

    Returns
    -------
    list of str
        One line per demonstrated direction, with the evidence inline.

    Raises
    ------
    GateVerificationError
        If either direction does not behave as specified.
    """
    limit = configured_limit(configuration)
    accept_in_limit(whitaker=whitaker, target=target, probe=probe)
    scored = reject_over_limit(
        whitaker=whitaker, target=target, limit=limit, probe=probe
    )
    return [
        f"in-limit example accepted at limit {limit}",
        f"over-limit example reported at {scored} (limit {limit})",
    ]


def accept_in_limit(*, whitaker: str, target: str, probe: Probe) -> None:
    """Require the in-limit build to pass.

    Parameters
    ----------
    whitaker : str
        The Whitaker launcher to run.
    target : str
        The target triple to check at.
    probe : callable
        Runs one probe invocation and returns its finished process.

    Raises
    ------
    GateVerificationError
        If the in-limit example is not accepted.
    """
    accepted = probe(whitaker=whitaker, target=target, over_limit=False)
    if accepted.returncode != 0:
        raise GateVerificationError(
            "the in-limit example did not pass:\n" + accepted.stdout + accepted.stderr
        )


def reject_over_limit(
    *, whitaker: str, target: str, limit: int, probe: Probe
) -> int:
    """Require the over-limit build to be reported, and return its score.

    Parameters
    ----------
    whitaker : str
        The Whitaker launcher to run.
    target : str
        The target triple to check at.
    limit : int
        The threshold the workspace configuration sets.
    probe : callable
        Runs one probe invocation and returns its finished process.

    Returns
    -------
    int
        The score the gate reported for the over-limit example.

    Raises
    ------
    GateVerificationError
        If the over-limit example passes, is reported without a usable
        diagnostic, or the diagnostic disagrees with the configuration.
    """
    reported = probe(whitaker=whitaker, target=target, over_limit=True)
    output = reported.stdout + reported.stderr
    if reported.returncode == 0:
        raise GateVerificationError(
            f"the over-limit example passed at a limit of {limit}:\n{output}"
        )
    scored, stated_limit = read_diagnostic(output)
    check_diagnostic(output, scored, stated_limit, limit)
    return scored


def read_diagnostic(output: str) -> tuple[int, int]:
    """Return the score and stated limit from the first complexity diagnostic.

    Parameters
    ----------
    output : str
        Everything the over-limit build wrote.

    Returns
    -------
    tuple of int
        The reported score and the limit the gate stated.

    Raises
    ------
    GateVerificationError
        If the build failed without a complexity diagnostic.
    """
    diagnostics = COMPLEXITY_DIAGNOSTIC.findall(output)
    if not diagnostics:
        raise GateVerificationError(
            "the over-limit build failed without a complexity diagnostic:\n" + output
        )
    return (int(value) for value in diagnostics[0])


def check_diagnostic(output: str, scored: int, stated_limit: int, limit: int) -> None:
    """Require the diagnostic to describe a real, correctly configured failure.

    Parameters
    ----------
    output : str
        Everything the over-limit build wrote.
    scored : int
        The score the diagnostic reported.
    stated_limit : int
        The limit the diagnostic stated.
    limit : int
        The threshold the workspace configuration sets.

    Raises
    ------
    GateVerificationError
        If the score is within its stated limit, the stated limit is not the
        configured one, or the diagnostic names the wrong example.
    """
    if scored <= stated_limit:
        raise GateVerificationError(
            f"the reported score {scored} is within the stated limit {stated_limit}"
        )
    if stated_limit != limit:
        raise GateVerificationError(
            f"the gate stated a limit of {stated_limit}, but dylint.toml sets {limit}"
        )
    check_named(output)


def check_named(output: str) -> None:
    """Require the diagnostic to name the over-limit example and nothing else.

    Parameters
    ----------
    output : str
        Everything the over-limit build wrote.

    Raises
    ------
    GateVerificationError
        If the over-limit example is absent or the in-limit one is named.
    """
    if OVER_LIMIT_FUNCTION not in output:
        raise GateVerificationError(
            f"the diagnostic names no {OVER_LIMIT_FUNCTION!r}:\n" + output
        )
    if IN_LIMIT_FUNCTION in output:
        raise GateVerificationError(
            f"the diagnostic names the in-limit example {IN_LIMIT_FUNCTION!r}:\n"
            + output
        )


app = cyclopts.App(
    name="verify-windows-complexity-gate",
    help=__doc__.splitlines()[0],
)


@app.default
def verify_command(
    *, whitaker: str = "whitaker", target: str = "x86_64-pc-windows-msvc"
) -> int:
    """Verify both directions and report the evidence.

    Parameters
    ----------
    whitaker : str
        The Whitaker launcher to run.
    target : str
        The target triple to check at.

    Returns
    -------
    int
        ``0`` when both directions behaved as specified, ``1`` otherwise.
    """
    try:
        lines = verify(
            whitaker=whitaker,
            target=target,
            configuration=read_configuration(),
            probe=host_probe(),
        )
    except GateVerificationError as error:
        print(f"windows complexity gate: {error}")
        return 1
    for line in lines:
        print(f"windows complexity gate: {line}")
    return 0


if __name__ == "__main__":
    # The command's return value is the exit status, but cyclopts did not
    # apply it until 4.0, so `app()` alone exits 0 on every version this
    # script's floor once admitted. The self-test would then pass while
    # reporting a failure. Raising here works on every version.
    raise SystemExit(app())
