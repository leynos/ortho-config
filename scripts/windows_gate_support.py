"""Launcher-command parsing shared by the Windows gate helper scripts.

Both :mod:`whitaker_windows_target` and :mod:`verify_windows_complexity_gate`
accept a ``WHITAKER`` value that may be one executable or a command with
arguments, and may quote a Windows path. They must split and unquote it the
same way, so the two behaviours live here rather than in two copies that can
drift apart.

Run via ``make test`` and the doctest lane ``make test-workflow-contracts``
(directly with ``pytest`` when checking this module alone).
"""

from __future__ import annotations

import shlex


def unquote(word: str) -> str:
    """Remove one pair of enclosing quotes from a word.

    Non-POSIX splitting keeps the quotes that delimit a Windows path, and
    `shutil.which` cannot resolve a path that still carries them. Backslashes
    are untouched, which is the reason the non-POSIX mode is used at all.

    Parameters
    ----------
    word : str
        One word, possibly quoted.

    Returns
    -------
    str
        The word without its enclosing quotes.

    Examples
    --------
    >>> unquote('"C:\\\\Program Files\\\\Whitaker\\\\whitaker.exe"')
    'C:\\\\Program Files\\\\Whitaker\\\\whitaker.exe'
    >>> unquote("whitaker")
    'whitaker'
    """
    if len(word) < 2:
        return word
    opening, closing = word[0], word[-1]
    if opening != closing:
        return word
    if opening not in ('"', "'"):
        return word
    return word[1:-1]


def split_launcher(launcher: str, *, platform: str) -> list[str]:
    """Return the argv for a launcher command, without running a shell.

    `WHITAKER` may name one executable or a command with arguments, such as
    `env whitaker`, so the first word is what names the directory to search.
    On POSIX the tokens are what ``shlex`` produced: quotes delimit words and
    are removed, while a quoted character that is not delimiter syntax stays
    literal. On Windows the non-POSIX split keeps the backslashes a path
    needs, and `unquote` then removes the enclosing quotes that `which`
    cannot resolve.

    Parameters
    ----------
    launcher : str
        The launcher as the caller configured it.
    platform : str
        The host platform name, as ``os.name`` reports it; ``"nt"`` selects
        the Windows parsing path.

    Returns
    -------
    list of str
        The command and its leading arguments.

    Examples
    --------
    >>> split_launcher("whitaker", platform="posix")
    ['whitaker']
    >>> split_launcher("env whitaker", platform="posix")
    ['env', 'whitaker']
    >>> split_launcher("bash -c '\\"whitaker\\" \\"$@\\"' --", platform="posix")
    ['bash', '-c', '"whitaker" "$@"', '--']
    >>> split_launcher('"C:\\\\Program Files\\\\Whitaker\\\\whitaker.exe"', platform="nt")
    ['C:\\\\Program Files\\\\Whitaker\\\\whitaker.exe']
    """
    if platform != "nt":
        return shlex.split(launcher, posix=True)
    return [unquote(word) for word in shlex.split(launcher, posix=False)]
