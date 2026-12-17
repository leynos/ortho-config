"""Presentation layer for the Windows-target provisioning commands.

The survey and install code produces typed results (:class:`SurveyResult`,
:class:`InstallOutcome`) and computes no messages. This module turns those
results into the lines an operator reads and the exit status a Make recipe
sees, so policy and presentation stay apart and the command bodies stay thin.
"""

from __future__ import annotations

import typing as typ
from dataclasses import dataclass

from whitaker_channel_model import (
    InstallOutcome,
    SurveyResult,
    ToolchainLookupError,
)

#: The prefix every message from this helper carries.
PREFIX: typ.Final[str] = "whitaker windows target: "


@dataclass(frozen=True)
class CommandReport:
    """The lines a command prints and the exit status it returns.

    Attributes
    ----------
    lines : tuple of str
        The messages to print, in order.
    status : int
        The exit status the command maps its result to.
    """

    lines: tuple[str, ...]
    status: int


def _configured_lines(result: SurveyResult) -> list[str]:
    """Return the report line for an unreadable configured channel, if any.

    Parameters
    ----------
    result : SurveyResult
        The survey whose configured channel reading is reported.

    Returns
    -------
    list of str
        One line when the dry run failed, empty otherwise.
    """
    if result.configured.reason is None:
        return []
    return [
        f"{PREFIX}configured channel unavailable: {result.configured.reason}"
    ]


def _absent_lines(absent: typ.Sequence[str]) -> list[str]:
    """Return the lines that report staged channels with no toolchain.

    Parameters
    ----------
    absent : sequence of str
        The candidate channels ``rustup`` does not have.

    Returns
    -------
    list of str
        One line per absent channel.
    """
    return [
        f"{PREFIX}{channel} is staged but its toolchain is "
        "not installed; skipping it"
        for channel in absent
    ]


def present_lookup_error(error: ToolchainLookupError) -> CommandReport:
    """Format a toolchain lookup failure as a command report.

    Parameters
    ----------
    error : ToolchainLookupError
        The failure raised while surveying.

    Returns
    -------
    CommandReport
        The failure line and a non-zero status.
    """
    return CommandReport((f"{PREFIX}{error}",), 1)


def present_check(result: SurveyResult, target: str) -> CommandReport:
    """Format the result of a ``check`` survey for the operator.

    Parameters
    ----------
    result : SurveyResult
        The completed survey.
    target : str
        The target triple the gate needs.

    Returns
    -------
    CommandReport
        The report lines and ``0`` when every candidate has the target, ``1``
        when one is missing.
    """
    lines = _configured_lines(result)
    lines.extend(_absent_lines(result.absent))
    for channel in result.satisfied:
        lines.append(f"{PREFIX}{target} is installed for {channel}")
    if result.missing:
        lines.append(
            f"{PREFIX}{target} is missing from "
            + ", ".join(result.missing)
            + ".\nRun `make install-whitaker-windows-target` to add it."
        )
        return CommandReport(tuple(lines), 1)
    return CommandReport(tuple(lines), 0)


def present_install(outcome: InstallOutcome, target: str) -> CommandReport:
    """Format the result of an ``install`` run for the operator.

    Parameters
    ----------
    outcome : InstallOutcome
        The completed install attempt.
    target : str
        The target triple that was to be installed.

    Returns
    -------
    CommandReport
        The report lines and ``0`` when every candidate has the target, ``1``
        when an add failed.
    """
    result = outcome.survey
    lines = _configured_lines(result)
    lines.extend(_absent_lines(result.absent))
    for channel in outcome.installed:
        lines.append(f"{PREFIX}{target} installed for {channel}")
    if outcome.failed_channel is not None:
        lines.append(
            f"{PREFIX}{target} not installed for "
            f"{outcome.failed_channel}: {outcome.error}"
        )
        return CommandReport(tuple(lines), 1)
    if not result.missing:
        lines.append(
            f"{PREFIX}{target} is installed for " + ", ".join(result.satisfied)
        )
    return CommandReport(tuple(lines), 0)


def emit(report: CommandReport) -> int:
    """Print a report's lines and return its status.

    Parameters
    ----------
    report : CommandReport
        The report to emit.

    Returns
    -------
    int
        The report's exit status.
    """
    for line in report.lines:
        print(line)
    return report.status
