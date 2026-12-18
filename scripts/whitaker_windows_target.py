#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14"
# dependencies = ["cyclopts>=4"]
# ///
"""Keep Whitaker's suite toolchain able to build the Windows target.

Whitaker's lints run inside a compiler driver, so the suite only scores the
``cfg`` surface that compiler was asked to build. The host pass in
``make lint-whitaker`` therefore scores no ``#[cfg(windows)]`` item at all: the
compiler removes those before any lint sees them. ``make
lint-whitaker-windows`` asks for the Windows target instead, which keeps them.

That cross-check needs the Windows target's ``rust-std`` component in the
toolchain the suite runs on. That toolchain is the installer's, not the one
``rust-toolchain.toml`` pins, so the component cannot be added by a bare
``rustup target add``: the channel has to be discovered first. This module owns
the ``check`` and ``install`` commands, their messages, and the CLI wiring;
discovery and classification live in :mod:`whitaker_survey` and
:mod:`whitaker_toolchain`, and the launcher lookup in :mod:`whitaker_installer`.

Two sources name a channel, and they are not always the same one:

- ``whitaker-installer list --json`` reports the channels whose suite is
  staged, which is what ``cargo dylint`` can load.
- ``whitaker-installer install --dry-run`` reports the channel the installer
  would build for now, which is what a *successful* install stages.

An upgrade can advance the second without completing the first, and the
bootstrap record the lint run reads keeps naming the suite that survived. So
the candidate set is the union of both: provisioning only the configured
channel would leave the surviving suite without its ``rust-std``, and
provisioning only the staged ones would leave a first install unprovisioned.
Channels whose toolchain ``rustup`` does not have are reported and skipped,
because neither a suite nor a component can run on a compiler that is absent.

Run via ``make install-whitaker-windows-target`` or
``make check-whitaker-windows-target``.
"""

from __future__ import annotations

import os
import shutil
import typing as typ
from dataclasses import dataclass

import cyclopts

from whitaker_channel_model import (
    DEFAULT_LAUNCHER,
    DEFAULT_TARGET,
    SurveyResult,
    ToolchainLookupError,
    ToolchainRequest,
)
from whitaker_installer import (
    ExecutableCheck,
    PathLookup,
    default_installer,
    is_executable as default_is_executable,
)
from whitaker_report import (
    CommandReport,
    emit,
    present_check,
    present_install,
    present_lookup_error,
)
from whitaker_survey import apply_installs, survey
from whitaker_toolchain import Runner, run_command


@dataclass(frozen=True)
class Seams:
    """The process, filesystem and platform lookups a provisioning command uses.

    Attributes
    ----------
    runner : callable
        The process runner to invoke the installer and ``rustup`` through.
    which : callable
        The ``PATH`` lookup to resolve the launcher with.
    platform : str
        The host platform name, as ``os.name`` reports it.
    is_executable : callable
        The predicate that decides whether a candidate installer path is
        runnable.
    """

    runner: Runner
    which: PathLookup
    platform: str
    is_executable: ExecutableCheck


def _survey_for(
    request: ToolchainRequest, seams: Seams
) -> SurveyResult | CommandReport:
    """Survey the toolchains, reporting a lookup failure as a command report.

    Parameters
    ----------
    request : ToolchainRequest
        The target, launcher and optional explicit installer.
    seams : Seams
        The process, filesystem and platform seams to survey through.

    Returns
    -------
    SurveyResult or CommandReport
        The survey, or the failure report when the toolchains cannot be read.
    """
    installer = request.installer or default_installer(
        request.launcher,
        which=seams.which,
        platform=seams.platform,
        is_executable=seams.is_executable,
    )
    try:
        return survey(installer, request.target, runner=seams.runner)
    except ToolchainLookupError as error:
        return present_lookup_error(error)


def check(request: ToolchainRequest, seams: Seams) -> int:
    """Report whether the Windows target is installed for the suite's toolchain.

    Parameters
    ----------
    request : ToolchainRequest
        The target, launcher and optional explicit installer.
    seams : Seams
        The process and PATH lookups to survey through.

    Returns
    -------
    int
        ``0`` when every installed candidate has the target, ``1`` otherwise.
    """
    result = _survey_for(request, seams)
    if isinstance(result, CommandReport):
        return emit(result)
    return emit(present_check(result, request.target))


def install(request: ToolchainRequest, seams: Seams) -> int:
    """Install the Windows target for every suite toolchain that lacks it.

    A failure stops the run but keeps whatever was already installed, so a
    retry surveys the completed ones rather than starting over.

    Parameters
    ----------
    request : ToolchainRequest
        The target, launcher and optional explicit installer.
    seams : Seams
        The process and PATH lookups to survey through.

    Returns
    -------
    int
        ``0`` when every candidate has the target, ``1`` when one could not be
        installed or the suite's toolchain could not be determined.
    """
    result = _survey_for(request, seams)
    if isinstance(result, CommandReport):
        return emit(result)
    outcome = apply_installs(result, request.target, runner=seams.runner)
    return emit(present_install(outcome, request.target))


def _host_seams() -> Seams:
    """Return the process, filesystem and platform seams of the running host.

    Returns
    -------
    Seams
        The host's process runner, ``PATH`` lookup, platform name and
        executable predicate.
    """
    return Seams(
        runner=run_command,
        which=shutil.which,
        platform=os.name,
        is_executable=default_is_executable,
    )


def _request(
    *, target: str, launcher: str, installer: str | None
) -> ToolchainRequest:
    """Build the provisioning request from the CLI options.

    Parameters
    ----------
    target : str
        The target triple.
    launcher : str
        The Whitaker launcher.
    installer : str or None
        An explicit installer.

    Returns
    -------
    ToolchainRequest
        The request the command runs against the host seams.
    """
    return ToolchainRequest(target=target, launcher=launcher, installer=installer)


def _host_command(
    verb: typ.Callable[[ToolchainRequest, Seams], int],
) -> typ.Callable[..., int]:
    """Build a CLI command that runs *verb* against the host seams.

    Parameters
    ----------
    verb : callable
        The command body, taking the request and seams.

    Returns
    -------
    callable
        A CLI command accepting ``target``, ``launcher`` and ``installer``.
    """

    def command(
        *,
        target: str = DEFAULT_TARGET,
        launcher: str = DEFAULT_LAUNCHER,
        installer: str | None = None,
    ) -> int:
        """Run the command against the host's process and PATH lookups.

        Parameters
        ----------
        target : str
            The target triple the gate needs.
        launcher : str
            The Whitaker launcher whose installer decides which suite is surveyed.
        installer : str or None
            An explicit installer; ``None`` uses the one staged beside the
            launcher.

        Returns
        -------
        int
            The command's exit status.
        """
        request = _request(target=target, launcher=launcher, installer=installer)
        return verb(request, _host_seams())

    return command


check_command = _host_command(check)
install_command = _host_command(install)


app = cyclopts.App(
    name="whitaker-windows-target",
    help=__doc__.splitlines()[0],
)
app.command(check_command, name="check")
app.command(install_command, name="install")


if __name__ == "__main__":
    # The command's return value is the exit status, but cyclopts did not
    # apply it until 4.0, so `app()` alone exits 0 on every version this
    # script's floor once admitted. A missing target would then fail the
    # step silently. Raising here works on every version.
    raise SystemExit(app())
