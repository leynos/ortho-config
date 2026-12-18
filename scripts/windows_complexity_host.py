"""Host binding for the Windows complexity self-test.

``verify_windows_complexity_gate`` keeps its probe, its process control and
its environment as explicit parameters so the behaviour is testable without a
real launcher. This module is the one place that binds those parameters to
the running machine, keeping the host's ``subprocess``, signal, clock and
environment choices at the CLI boundary.
"""

from __future__ import annotations

import os
import subprocess  # noqa: S404 - the probe's process boundary is the subject.
import typing as typ

from windows_complexity_probe import (
    ProcessControl,
    Probe,
    ProbeRequest,
    group_alive,
    run_gate,
    signal_group,
)


def host_process_control() -> ProcessControl:
    """Return the process control bound to this host's processes and clock.

    Returns
    -------
    ProcessControl
        The host-bound signal, liveness, clock and platform seams.
    """
    platform = os.name
    return ProcessControl(
        popen=subprocess.Popen,
        signal_group=signal_group,
        group_alive=group_alive,
        uses_process_groups=platform != "nt",
        platform=platform,
    )


def host_probe() -> Probe:
    """Return the probe bound to this host's environment, process and clock.

    Returns
    -------
    callable
        A probe accepting ``whitaker``, ``target`` and ``over_limit``.
    """
    control = host_process_control()
    environment = os.environ

    def probe(
        *, whitaker: str, target: str, over_limit: bool
    ) -> subprocess.CompletedProcess[str]:
        """Run one probe invocation against the bound host processes.

        Parameters
        ----------
        whitaker : str
            The Whitaker launcher to run.
        target : str
            The target triple to check at.
        over_limit : bool
            Whether to enable the probe's over-limit example.

        Returns
        -------
        subprocess.CompletedProcess
            The finished process.
        """
        return run_gate(
            ProbeRequest(whitaker=whitaker, target=target, over_limit=over_limit),
            environment=environment,
            control=control,
        )

    return probe
