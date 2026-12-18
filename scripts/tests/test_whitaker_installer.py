"""Installer lookup with injected platform, predicate and launcher splitting.

The lookup has to behave differently on Windows and POSIX, and the tests
here cover both platforms without creating real files: the executable
predicate and the platform name are explicit parameters, so a fake predicate
can stand in for the filesystem and the suffix can be checked directly.

The POSIX quoting case covers a wrapped launcher whose script argument
contains literal double quotes. POSIX ``shlex`` has already removed the
delimiter quotes and must not have the inner quotes stripped again; the
Windows path still uses ``unquote`` to remove the quotes ``which`` cannot
resolve.

Run via ``make test``, which collects ``scripts/tests`` through
``PYTEST_FLAGS``.
"""

from __future__ import annotations

import pathlib
import sys
import typing as typ

SCRIPT_DIRECTORY: typ.Final[pathlib.Path] = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPT_DIRECTORY) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIRECTORY))

# The script directory is not a package, so the import follows the path
# insertion above; E402 is expected here and nowhere else.
from whitaker_installer import (  # noqa: E402
    PathLookup,
    default_installer,
    installer_beside,
    launcher_program,
)
from windows_gate_support import split_launcher  # noqa: E402

#: The installed launcher path the fakes resolve with the Windows suffix.
#: The path uses the host separator because ``pathlib.Path`` parses it; the
#: suffix and predicate seams are what the test exercises.
WINDOWS_LAUNCHER: typ.Final[str] = "/suite/whitaker.exe"

#: The installer staged beside :data:`WINDOWS_LAUNCHER`.
WINDOWS_INSTALLER: typ.Final[pathlib.Path] = pathlib.Path(
    "/suite/whitaker-installer.exe"
)

#: A launcher whose POSIX script argument has literal quotes.
QUOTED_LAUNCHER: typ.Final[str] = """bash -c '"whitaker" "$@"' --"""


def _lookup_only(*names: str) -> PathLookup:
    """Return a ``which`` double that resolves only *names*.

    Parameters
    ----------
    *names : str
        The command words the lookup resolves to themselves.

    Returns
    -------
    callable
        A lookup returning the word when it is in *names*, else ``None``.
    """
    return lambda word: word if word in names else None


def test_installer_beside_uses_the_injected_platform_suffix_and_predicate() -> None:
    """The Windows suffix and the executable predicate are both injected seams."""
    seen: list[pathlib.Path] = []

    def is_executable(candidate: pathlib.Path) -> bool:
        """Accept only the Windows installer path under test."""
        seen.append(candidate)
        return candidate == WINDOWS_INSTALLER

    which = _lookup_only(WINDOWS_LAUNCHER)
    installer = installer_beside(
        WINDOWS_LAUNCHER,
        which=which,
        platform="nt",
        is_executable=is_executable,
    )
    assert installer == WINDOWS_INSTALLER, (
        f"the Windows suffix must resolve {WINDOWS_INSTALLER}: {installer}"
    )
    assert seen == [WINDOWS_INSTALLER], (
        f"the predicate must decide the candidate: {seen}"
    )


def test_default_installer_falls_back_when_the_predicate_rejects() -> None:
    """A launcher with no executable installer beside it names the PATH tool."""
    which = _lookup_only(WINDOWS_LAUNCHER)
    installer = default_installer(
        WINDOWS_LAUNCHER,
        which=which,
        platform="nt",
        is_executable=lambda candidate: candidate == "rejected",
    )
    assert installer == "whitaker-installer", (
        f"a rejected sibling must fall back to the PATH name: {installer}"
    )


def test_windows_split_launcher_removes_the_enclosing_quotes() -> None:
    """The Windows parsing path still unquotes the path ``which`` receives."""
    quoted = '"C:\\Program Files\\Whitaker\\whitaker.exe"'
    assert split_launcher(quoted, platform="nt") == [
        "C:\\Program Files\\Whitaker\\whitaker.exe"
    ], "the Windows split must remove the enclosing quotes"


def test_posix_launcher_keeps_literal_quotes_in_the_script_argument() -> None:
    """POSIX tokens are not unquoted a second time after ``shlex`` splits them."""
    assert split_launcher(QUOTED_LAUNCHER, platform="posix") == [
        "bash",
        "-c",
        '"whitaker" "$@"',
        "--",
    ], "the script argument must preserve its inner quotes"


def test_launcher_program_sees_the_literal_quoted_script_argument() -> None:
    """Launcher lookup passes POSIX tokens on unchanged, quotes included."""
    seen: list[str] = []

    def which(word: str) -> str | None:
        """Record every lookup word and resolve no command."""
        seen.append(word)
        return None

    assert launcher_program(
        QUOTED_LAUNCHER, which=which, platform="posix"
    ) is None, "no lookup word resolves in this double"
    assert '"whitaker" "$@"' in seen, (
        f"launcher_program must see the quoted script argument intact: {seen}"
    )
