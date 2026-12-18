"""Resolve which ``whitaker-installer`` belongs to a selected launcher.

The ``whitaker`` wrapper resolves ``whitaker-installer`` from its own
directory first and from ``PATH`` second, so the provisioning helper has to
search the same way. Naming the ``PATH`` installer unconditionally would
check, and provision, a different installation from the one the gate lints
with. The lookups take their ``PATH`` resolver as an explicit parameter so
tests can supply one without patching module attributes.
"""

from __future__ import annotations

import os
import pathlib
import typing as typ

from windows_gate_support import split_launcher

#: The installer executable's bare name when none is staged beside a launcher.
DEFAULT_INSTALLER: typ.Final[str] = "whitaker-installer"

#: Resolves a command word against ``PATH``.
PathLookup = typ.Callable[[str], str | None]

#: Reports whether a candidate path is an executable file.
ExecutableCheck = typ.Callable[[pathlib.Path], bool]


def is_executable(path: pathlib.Path) -> bool:
    """Report whether *path* is a file this host can execute.

    This is the host predicate the provisioning CLI binds; tests inject a
    fake so the installer lookup needs no real files.

    Parameters
    ----------
    path : pathlib.Path
        The candidate installer path.

    Returns
    -------
    bool
        Whether the path is an executable file.
    """
    return path.is_file() and os.access(path, os.X_OK)


def launcher_program(
    launcher: str, *, which: PathLookup, platform: str
) -> pathlib.Path | None:
    """Return the executable a launcher command runs, as an absolute path.

    A launcher may carry arguments: `env /opt/suite/bin/whitaker` wraps the
    executable this helper has to search beside, and resolving `env` instead
    would look in the wrong directory. So the program is the last word that
    ``which`` resolves, which handles a wrapper, a bare name, a relative path
    and a program followed by options. An argument that happens to name an
    executable is the price of not parsing the command, and the first word is
    the fallback when no word resolves.

    Parameters
    ----------
    launcher : str
        The launcher as the caller configured it.
    which : callable
        The ``PATH`` lookup to resolve each word with.
    platform : str
        The host platform name, as ``os.name`` reports it.

    Returns
    -------
    pathlib.Path or None
        The absolute path of the program, or ``None`` when nothing resolves.
    """
    for word in reversed(split_launcher(launcher, platform=platform)):
        resolved = which(word)
        if resolved:
            # Absolute, but not resolved through symlinks: the wrapper finds
            # its installer beside the path it was invoked as, which is where
            # `BASH_SOURCE[0]` points, not where a symlink leads.
            return pathlib.Path(resolved).absolute()
    return None


def installer_beside(
    launcher: str, *, which: PathLookup, platform: str, is_executable: ExecutableCheck
) -> pathlib.Path | None:
    """Return the installer staged beside *launcher*, when one is there.

    The path is absolute because the sibling has to survive being handed to a
    child process: a launcher given as `./whitaker` would otherwise yield a
    bare `whitaker-installer`, which that child resolves against its own
    `PATH` rather than against the directory the launcher lives in.

    Parameters
    ----------
    launcher : str
        The launcher as the caller configured it.
    which : callable
        The ``PATH`` lookup to resolve the launcher with.
    platform : str
        The host platform name, as ``os.name`` reports it; ``"nt"`` adds the
        Windows executable suffix.
    is_executable : callable
        The predicate that decides whether a candidate path is runnable.

    Returns
    -------
    pathlib.Path or None
        The installer beside the launcher, or ``None`` when there is none.
    """
    program = launcher_program(launcher, which=which, platform=platform)
    if program is None:
        return None
    suffix = ".exe" if platform == "nt" else ""
    candidate = program.with_name(f"{DEFAULT_INSTALLER}{suffix}")
    if is_executable(candidate):
        return candidate
    return None


def default_installer(
    launcher: str, *, which: PathLookup, platform: str, is_executable: ExecutableCheck
) -> str:
    """Return the installer to query for *launcher*.

    Parameters
    ----------
    launcher : str
        The launcher as the caller configured it.
    which : callable
        The ``PATH`` lookup to resolve the launcher with.
    platform : str
        The host platform name, as ``os.name`` reports it.
    is_executable : callable
        The predicate that decides whether a candidate path is runnable.

    Returns
    -------
    str
        The installer beside the launcher when there is one, and the bare name
        otherwise, which `PATH` then resolves.
    """
    beside = installer_beside(
        launcher, which=which, platform=platform, is_executable=is_executable
    )
    return str(beside) if beside else DEFAULT_INSTALLER
