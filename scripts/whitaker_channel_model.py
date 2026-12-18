"""Pure channel model and parsing for Whitaker's Windows-target helper.

The provisioning helper reasons about three things that are easy to conflate:
the channels an installer reports, the host-qualified toolchain identities
``rustup`` lists, and the target triple the gate needs. Everything in this
module is pure: parsers, candidate-set arithmetic, identity resolution, and
the small result types that later presentation code reads. Keeping the model
free of process and filesystem calls lets the round-trip rules be tested
without a fake toolchain.

Run via ``make install-whitaker-windows-target`` or
``make check-whitaker-windows-target``.
"""

from __future__ import annotations

import json
import typing as typ
from dataclasses import dataclass

#: The line ``whitaker-installer install --dry-run`` prints its toolchain on.
#: The installer writes its report to standard error, so both streams are read.
TOOLCHAIN_PREFIX: typ.Final[str] = "Toolchain: "

#: The default launcher. Its directory is where the wrapper looks first for the
#: installer, so it decides which installation this helper surveys.
DEFAULT_LAUNCHER: typ.Final[str] = "whitaker"

#: The default installer executable, used when none is staged beside the
#: launcher. It is on `PATH` on a machine where the wrapper works.
DEFAULT_INSTALLER: typ.Final[str] = "whitaker-installer"

#: The default target triple. Named here as well as in the Makefile because the
#: module is usable on its own, and the two are held equal by the contract test
#: `tests/workflow_contracts/windows_complexity_gate_test.py`.
DEFAULT_TARGET: typ.Final[str] = "x86_64-pc-windows-msvc"


class ToolchainLookupError(RuntimeError):
    """Raised when the suite's toolchain cannot be determined."""


@dataclass(frozen=True)
class ToolchainRequest:
    """The inputs a provisioning command needs from its caller.

    Attributes
    ----------
    target : str
        The target triple the gate needs.
    launcher : str
        The Whitaker launcher whose installer decides which suite is surveyed.
    installer : str or None
        An explicit installer; ``None`` uses the one staged beside the launcher.
    """

    target: str = DEFAULT_TARGET
    launcher: str = DEFAULT_LAUNCHER
    installer: str | None = None


@dataclass(frozen=True)
class ConfiguredChannel:
    """The channel the installer would stage, or why it could not be read.

    Attributes
    ----------
    channel : str or None
        The configured channel, or ``None`` when the dry run did not name one.
    reason : str or None
        Why no channel was named, or ``None`` when one was read.
    """

    channel: str | None
    reason: str | None


@dataclass(frozen=True)
class SurveyResult:
    """What one survey found, before any of it is turned into messages.

    Attributes
    ----------
    satisfied : tuple of str
        Installed toolchain identities that already have the target.
    missing : tuple of str
        Installed toolchain identities that still need the target.
    absent : tuple of str
        Candidate channels whose toolchain ``rustup`` does not have.
    configured : ConfiguredChannel
        The installer's configured channel, or why it could not be read.
    """

    satisfied: tuple[str, ...]
    missing: tuple[str, ...]
    absent: tuple[str, ...]
    configured: ConfiguredChannel


@dataclass(frozen=True)
class InstallOutcome:
    """What an install attempt did, before its report is formatted.

    Attributes
    ----------
    survey : SurveyResult
        The survey the attempt started from.
    installed : tuple of str
        The identities whose target was added before the run stopped.
    failed_channel : str or None
        The identity whose add failed, or ``None`` when every add succeeded.
    error : str or None
        The failure text for ``failed_channel``, or ``None`` on success.
    """

    survey: SurveyResult
    installed: tuple[str, ...]
    failed_channel: str | None
    error: str | None


def parse_toolchain(dry_run_output: str) -> str:
    """Return the toolchain channel named in an installer dry-run.

    Parameters
    ----------
    dry_run_output : str
        Everything ``whitaker-installer install --dry-run`` wrote.

    Returns
    -------
    str
        The channel, such as ``nightly-2026-05-28``.

    Raises
    ------
    ToolchainLookupError
        If no ``Toolchain:`` line is present, or it names nothing.

    Examples
    --------
    >>> parse_toolchain("Workspace root: /w\\nToolchain: nightly-2026-05-28\\n")
    'nightly-2026-05-28'
    >>> parse_toolchain("Toolchain:   \\n")
    Traceback (most recent call last):
    ...
    whitaker_channel_model.ToolchainLookupError: the installer named no toolchain
    """
    for line in dry_run_output.splitlines():
        if line.startswith(TOOLCHAIN_PREFIX):
            channel = line[len(TOOLCHAIN_PREFIX) :].strip()
            if channel:
                return channel
            raise ToolchainLookupError("the installer named no toolchain")
    raise ToolchainLookupError(
        f"the installer dry run carried no {TOOLCHAIN_PREFIX.strip()!r} line"
    )


def parse_staged_channels(listing: str) -> list[str]:
    """Return the channels a staged suite is reported for.

    Parameters
    ----------
    listing : str
        The output of ``whitaker-installer list --json``.

    Returns
    -------
    list of str
        The channels, in the order the installer reported them.

    Raises
    ------
    ToolchainLookupError
        If the document is not the expected JSON shape.

    Examples
    --------
    >>> parse_staged_channels('{"toolchains": [{"channel": "nightly-a"}]}')
    ['nightly-a']
    >>> parse_staged_channels('{"toolchains": []}')
    []
    """
    try:
        document = json.loads(listing)
        return [str(entry["channel"]) for entry in document["toolchains"]]
    except (json.JSONDecodeError, KeyError, TypeError) as error:
        raise ToolchainLookupError(
            f"the installer's suite listing is not the expected JSON: {error}"
        ) from error


def candidate_channels(
    configured: str | None, staged: typ.Iterable[str]
) -> list[str]:
    """Return every channel a suite could run on, without duplicates.

    Parameters
    ----------
    configured : str or None
        The channel the installer would build for now, or ``None`` when it
        could not report one.
    staged : iterable of str
        The channels whose suite is already staged.

    Returns
    -------
    list of str
        The union of the two, sorted so a report is order-stable.

    Examples
    --------
    >>> candidate_channels("nightly-b", ["nightly-a", "nightly-b"])
    ['nightly-a', 'nightly-b']
    >>> candidate_channels("nightly-b", [])
    ['nightly-b']
    >>> candidate_channels(None, ["nightly-a"])
    ['nightly-a']
    """
    channels = {*staged}
    if configured is not None:
        channels.add(configured)
    return sorted(channels)


def resolve_toolchains(channel: str, toolchains: typ.Iterable[str]) -> list[str]:
    """Return the installed toolchains *channel* names, by ``rustup``'s names.

    Rustup permits any host, not only the ones this repository builds on, so
    the host is never enumerated here: a name matches when it is the channel
    or the channel plus a host. The host-qualified identities are returned
    rather than the bare channel because they are what the later `rustup`
    queries and installs use. Naming the bare channel would let rustup infer
    the default host, so an installed musl build could stand as proof that the
    unqualified name resolves, and the next query would install a GNU
    compiler to answer. The exact name, when ``rustup`` reports one, comes
    first.

    Parameters
    ----------
    channel : str
        The channel to look for, such as ``nightly-2026-05-28``.
    toolchains : iterable of str
        The names ``rustup toolchain list`` reported.

    Returns
    -------
    list of str
        One identity per installed toolchain naming the channel, empty when
        there is none.

    Examples
    --------
    >>> resolve_toolchains("nightly-a", ["nightly-a-x86_64-unknown-linux-gnu"])
    ['nightly-a-x86_64-unknown-linux-gnu']
    >>> resolve_toolchains("nightly-a", ["nightly-a-x86_64-unknown-linux-musl"])
    ['nightly-a-x86_64-unknown-linux-musl']
    >>> resolve_toolchains("nightly-a", ["nightly-b-x86_64-unknown-linux-gnu"])
    []
    >>> resolve_toolchains("nightly-a", ["nightly-a-x86_64-unknown-linux-gnu", "nightly-a"])
    ['nightly-a', 'nightly-a-x86_64-unknown-linux-gnu']
    """
    named = [
        name for name in toolchains if name == channel or name.startswith(f"{channel}-")
    ]
    return [name for name in named if name == channel] + [
        name for name in named if name != channel
    ]
