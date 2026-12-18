"""Gather and classify Whitaker's candidate toolchains for the Windows target.

A survey reads the installer's configured and staged channels, resolves each
candidate to the host-qualified identities ``rustup`` reports, then asks
which identities already have the target. The accumulator is pure: the process
queries live in :mod:`whitaker_toolchain`, and their answers are passed to
:class:`ToolchainReport` as data.
"""

from __future__ import annotations

import typing as typ

from whitaker_channel_model import (
    ConfiguredChannel,
    InstallOutcome,
    SurveyResult,
    ToolchainLookupError,
    candidate_channels,
    resolve_toolchains,
)
from whitaker_toolchain import (
    Runner,
    configured_channel,
    install_target,
    installed_targets,
    installed_toolchains,
    staged_channels,
)


class ToolchainReport:
    """Accumulate which toolchains satisfy, need, or cannot take a target.

    The class is a pure accumulator: every process query happens in
    :func:`survey`, which passes the resolved identities and their installed
    targets here as data.
    """

    def __init__(self) -> None:
        """Start an empty report."""
        self.satisfied: list[str] = []
        self.missing: list[str] = []
        self.absent: list[str] = []

    def add_channel(
        self,
        channel: str,
        identities: typ.Sequence[str],
        targets_by_identity: typ.Mapping[str, typ.AbstractSet[str]],
        target: str,
    ) -> None:
        """Record one candidate channel's outcome from already-gathered state.

        Parameters
        ----------
        channel : str
            The channel to place.
        identities : sequence of str
            The installed toolchain identities that resolve *channel*, in
            preference order.
        targets_by_identity : mapping
            Each installed identity to the triples it already has.
        target : str
            The target triple the gate needs.
        """
        if not identities:
            self.absent.append(channel)
            return
        for identity in identities:
            self._add_identity(
                identity, targets_by_identity.get(identity, frozenset()), target
            )

    def _add_identity(
        self, identity: str, targets: typ.AbstractSet[str], target: str
    ) -> None:
        """Record whether one installed identity has the target.

        Parameters
        ----------
        identity : str
            The toolchain identity ``rustup`` reported.
        targets : set of str
            The triples already installed for *identity*.
        target : str
            The target triple the gate needs.
        """
        if target in targets:
            self.satisfied.append(identity)
        else:
            self.missing.append(identity)


def _resolve_candidates(
    installer: str, *, runner: Runner
) -> tuple[
    ConfiguredChannel,
    list[str],
    dict[str, tuple[str, ...]],
]:
    """Read both channel sources and resolve them to installed identities.

    Parameters
    ----------
    installer : str
        The installer executable to query.
    runner : callable
        The process runner to invoke the installer and ``rustup`` through.

    Returns
    -------
    tuple
        The configured channel reading, the sorted candidate channels, and
        each channel's installed identities.
    """
    # The configured channel is read with `check=False`, so a dry run the
    # installer cannot verify leaves the staged suites surveyable. Staged
    # channels are read next, and a launch failure still raises because then
    # nothing can be discovered.
    configured = configured_channel(installer, runner=runner)
    channels = candidate_channels(
        configured.channel, staged_channels(installer, runner=runner)
    )
    toolchains = installed_toolchains(runner=runner)
    identities = {
        channel: tuple(resolve_toolchains(channel, toolchains)) for channel in channels
    }
    return configured, channels, identities


def _targets_by_identity(
    identities: typ.Mapping[str, tuple[str, ...]], *, runner: Runner
) -> dict[str, set[str]]:
    """Ask ``rustup`` for the installed triples of every resolved identity.

    Parameters
    ----------
    identities : mapping
        Each channel to the identities that resolve it.
    runner : callable
        The process runner to invoke ``rustup`` through.

    Returns
    -------
    dict
        Each identity's installed triples.
    """
    return {
        identity: installed_targets(identity, runner=runner)
        for identity in sorted(
            {identity for resolved in identities.values() for identity in resolved}
        )
    }


def _classify(
    channels: typ.Sequence[str],
    identities: typ.Mapping[str, tuple[str, ...]],
    targets_by_identity: typ.Mapping[str, typ.AbstractSet[str]],
    target: str,
) -> ToolchainReport:
    """Record every candidate channel's outcome in a fresh report.

    Parameters
    ----------
    channels : sequence of str
        The candidate channels to classify.
    identities : mapping
        Each channel to the installed identities that resolve it.
    targets_by_identity : mapping
        Each identity to the triples it already has.
    target : str
        The target triple the gate needs.

    Returns
    -------
    ToolchainReport
        The classified report.
    """
    report = ToolchainReport()
    for channel in channels:
        report.add_channel(channel, identities[channel], targets_by_identity, target)
    return report


def _no_candidate_message(
    report: ToolchainReport, configured: ConfiguredChannel
) -> str:
    """Describe why no candidate toolchain could be surveyed.

    Parameters
    ----------
    report : ToolchainReport
        The empty report whose absent channels are named.
    configured : ConfiguredChannel
        The installer's configured channel reading, including any failure.

    Returns
    -------
    str
        The absent channels, plus the dry-run failure when one was recorded.
    """
    absent = ", ".join(report.absent or ["none reported"])
    message = f"no candidate Whitaker toolchain is installed: {absent}"
    if configured.reason is not None:
        message += f"; configured channel unavailable: {configured.reason}"
    return message


def survey(installer: str, target: str, *, runner: Runner) -> SurveyResult:
    """Report which installed toolchains have, need, or cannot take the target.

    Parameters
    ----------
    installer : str
        The installer executable to query.
    target : str
        The target triple the gate needs.
    runner : callable
        The process runner to invoke the installer and ``rustup`` through.

    Returns
    -------
    SurveyResult
        The classified identities, absent channels, and configured channel
        reading.

    Raises
    ------
    ToolchainLookupError
        If no candidate channel has an installed toolchain, because then
        there is nothing to provision and nothing that could run the suite.
    """
    configured, channels, identities = _resolve_candidates(
        installer, runner=runner
    )
    report = _classify(
        channels, identities, _targets_by_identity(identities, runner=runner), target
    )
    if not report.satisfied and not report.missing:
        raise ToolchainLookupError(_no_candidate_message(report, configured))
    return SurveyResult(
        satisfied=tuple(report.satisfied),
        missing=tuple(report.missing),
        absent=tuple(report.absent),
        configured=configured,
    )


def apply_installs(
    result: SurveyResult, target: str, *, runner: Runner
) -> InstallOutcome:
    """Add the target to each missing identity, stopping at the first failure.

    Parameters
    ----------
    result : SurveyResult
        The survey whose missing identities need the target.
    target : str
        The target triple to add.
    runner : callable
        The process runner to invoke ``rustup`` through.

    Returns
    -------
    InstallOutcome
        The identities installed before any failure, and the failure itself.
    """
    installed: list[str] = []
    for channel in result.missing:
        try:
            install_target(channel, target, runner=runner)
        except ToolchainLookupError as error:
            return InstallOutcome(result, tuple(installed), channel, str(error))
        installed.append(channel)
    return InstallOutcome(result, tuple(installed), None, None)
