"""Bounded process queries for Whitaker's toolchain helper.

Every command this module runs is local, inspects installed state, and
receives its process runner and deadlines as explicit parameters. The runner
is injected rather than reached through a module attribute so tests can supply
a scripted toolchain world, while production binds the default at the CLI
boundary.
"""

from __future__ import annotations

import subprocess  # noqa: S404 - the installer and rustup are the subject.
import typing as typ

from whitaker_channel_model import (
    ConfiguredChannel,
    ToolchainLookupError,
    parse_staged_channels,
    parse_toolchain,
)

#: A query's ceiling. Each one inspects local state and none compiles, so a
#: query that outlives this is hung rather than slow.
QUERY_DEADLINE_SECONDS: typ.Final[int] = 300

#: An install's ceiling. It may download the target's standard library.
INSTALL_DEADLINE_SECONDS: typ.Final[int] = 1800

#: Runs one bounded command and returns its finished process.
Runner = typ.Callable[..., subprocess.CompletedProcess[str]]


def run_command(
    argv: list[str],
    *,
    deadline: int,
    check: bool = True,
) -> subprocess.CompletedProcess[str]:
    """Run one local query or install, capturing both streams.

    Parameters
    ----------
    argv : list of str
        The command line, already split.
    deadline : int
        Seconds the command may take before it is treated as hung.
    check : bool
        Whether a non-zero exit is an error.

    Returns
    -------
    subprocess.CompletedProcess
        The finished process.

    Raises
    ------
    ToolchainLookupError
        If the command cannot be run, fails under ``check=True``, or outlives
        its deadline. A checked failure includes the command's captured
        diagnostic; an unchecked one is returned for the caller to inspect.
    """
    # `subprocess` rather than `cuprum`, which the scripting standards
    # otherwise require: every call here is bounded by a deadline, and
    # `cuprum` 0.1.0 (the pinned version) has none. A stalled `rustup` or
    # installer would occupy a gate indefinitely without it. `cuprum`
    # 0.2.0b2 adds a `timeout`; move to it once that is no longer a beta.
    try:
        return subprocess.run(  # noqa: S603 - a fixed argv, no shell.
            argv,
            check=check,
            capture_output=True,
            text=True,
            timeout=deadline,
        )
    except subprocess.CalledProcessError as error:
        detail = (error.stderr or error.stdout or "").strip()
        message = f"{argv[0]} failed with exit status {error.returncode}"
        if detail:
            message = f"{message}: {detail}"
        raise ToolchainLookupError(message) from error
    except (OSError, subprocess.SubprocessError) as error:
        raise ToolchainLookupError(f"{argv[0]} failed: {error}") from error


def configured_channel(installer: str, *, runner: Runner) -> ConfiguredChannel:
    """Return the channel Whitaker's installer would build its suite for.

    A dry run verifies that its configured toolchain is installed before it
    prints anything, so an upgrade that advanced the configuration without
    staging the new suite makes it fail. That is precisely the state the
    staged channels exist to survive, so a failed dry run yields a result with
    no channel and the reason, rather than aborting the survey. A launch
    failure — no installer at all — still raises, because then nothing can be
    discovered.

    Parameters
    ----------
    installer : str
        The installer executable to query.
    runner : callable
        The process runner to invoke the installer through.

    Returns
    -------
    ConfiguredChannel
        The channel the next install would stage, or the reason it named none.
    """
    completed = runner(
        [installer, "install", "--dry-run"],
        deadline=QUERY_DEADLINE_SECONDS,
        check=False,
    )
    if completed.returncode != 0:
        detail = (completed.stderr or "").strip().splitlines()
        reason = f"the installer dry run exited {completed.returncode}"
        if detail:
            reason = f"{reason}: {detail[0]}"
        return ConfiguredChannel(None, reason)
    try:
        return ConfiguredChannel(
            parse_toolchain(completed.stdout + completed.stderr), None
        )
    except ToolchainLookupError as error:
        return ConfiguredChannel(None, str(error))


def staged_channels(installer: str, *, runner: Runner) -> list[str]:
    """Return the channels whose suite Whitaker has already staged.

    Parameters
    ----------
    installer : str
        The installer executable to query.
    runner : callable
        The process runner to invoke the installer through.

    Returns
    -------
    list of str
        The staged channels, empty when nothing is staged yet.
    """
    completed = runner([installer, "list", "--json"], deadline=QUERY_DEADLINE_SECONDS)
    return parse_staged_channels(completed.stdout)


def installed_toolchains(*, runner: Runner) -> list[str]:
    """Return the toolchains ``rustup`` already has, as ``rustup`` names them.

    The names keep their host qualifier, because which hosts exist is
    ``rustup``'s answer and not something to reconstruct from a list here.
    ``installed_targets`` compares a channel against these names instead.

    ``rustup target list --toolchain`` is deliberately not used to decide
    whether a toolchain exists: rustup installs a missing one on demand, so
    that query would download a compiler to answer "is it installed?".

    Parameters
    ----------
    runner : callable
        The process runner to invoke ``rustup`` through.

    Returns
    -------
    list of str
        The installed toolchains, host qualifier included.
    """
    completed = runner(["rustup", "toolchain", "list"], deadline=QUERY_DEADLINE_SECONDS)
    return [
        line.split()[0] for line in completed.stdout.splitlines() if line.strip()
    ]


def installed_targets(toolchain: str, *, runner: Runner) -> set[str]:
    """Return the triples ``rustup`` has for one installed *toolchain*.

    Parameters
    ----------
    toolchain : str
        A name ``rustup toolchain list`` reported, host qualifier included.
    runner : callable
        The process runner to invoke ``rustup`` through.

    Returns
    -------
    set of str
        The installed triples, empty when the toolchain has none.
    """
    completed = runner(
        ["rustup", "target", "list", "--installed", "--toolchain", toolchain],
        deadline=QUERY_DEADLINE_SECONDS,
    )
    return set(completed.stdout.split())


def install_target(toolchain: str, target: str, *, runner: Runner) -> None:
    """Add *target*'s standard library to one installed *toolchain*.

    The argument is an identity ``rustup`` reported, not a bare channel, for
    the reason `resolve_toolchains` returns those: a bare channel lets rustup
    infer the default host, which may be a compiler that is not installed.

    Parameters
    ----------
    toolchain : str
        The toolchain identity to extend.
    target : str
        The target triple to add.
    runner : callable
        The process runner to invoke ``rustup`` through.
    """
    runner(
        ["rustup", "target", "add", "--toolchain", toolchain, target],
        deadline=INSTALL_DEADLINE_SECONDS,
    )
