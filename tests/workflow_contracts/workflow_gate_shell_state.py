"""Shell policy and option state for the Windows complexity gate contract.

GitHub runs a Linux step with an unspecified shell as ``bash -e {0}`` (no
``pipefail``), while an explicit ``shell: bash`` enables it. A step may also
change the state with ``set`` invocations, and the last one wins. This module
resolves the effective starting policy and replays those invocations in order.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import itertools
import re
import typing as typ

#: A `set` invocation and the option words that follow it.
SET_COMMAND: typ.Final[re.Pattern[str]] = re.compile(
    r"(?<![\w-])set\s+([^\n;&|]+)"
)

#: A short option cluster on a `set` command, such as `+e` or `-euo`.
SET_OPTION: typ.Final[re.Pattern[str]] = re.compile(r"[-+][A-Za-z]+")


def shell_has_pipefail(
    step: typ.Mapping[str, object], job: typ.Mapping[str, object] | None = None
) -> bool:
    """Report whether the effective shell for *step* enables ``pipefail``.

    An unspecified Linux shell is ``bash -e {0}``, which has no ``pipefail``.
    An explicit ``shell: bash`` is GitHub's ``bash --noprofile --norc -eo
    pipefail {0}``, and a custom shell command enables it only when the
    command names ``pipefail``. A job ``defaults.run.shell`` applies when the
    step names none.

    Parameters
    ----------
    step : Mapping
        The parsed step.
    job : Mapping or None
        The parsed job whose defaults apply.

    Returns
    -------
    bool
        Whether the shell starts with ``pipefail`` enabled.

    Examples
    --------
    >>> shell_has_pipefail({"run": "make lint"})
    False
    >>> shell_has_pipefail({"run": "make lint", "shell": "bash"})
    True
    >>> shell_has_pipefail({"run": "make lint", "shell": "bash -e {0}"})
    False
    >>> shell_has_pipefail(
    ...     {"run": "make lint"}, {"defaults": {"run": {"shell": "bash"}}}
    ... )
    True
    """
    shell = step.get("shell")
    if shell is None and job is not None:
        defaults = job.get("defaults")
        if isinstance(defaults, dict):
            run = defaults.get("run")
            if isinstance(run, dict):
                shell = run.get("shell")
    if shell is None:
        return False
    text = str(shell).strip()
    if text == "bash":
        return True
    return "pipefail" in text


def shell_states(before: str, *, pipefail: bool) -> tuple[bool, bool]:
    """Return the errexit and pipefail state when *before* ends.

    Parameters
    ----------
    before : str
        The script text before the gate command.
    pipefail : bool
        Whether the effective shell starts with ``pipefail`` enabled.

    Returns
    -------
    tuple of bool
        Whether errexit and ``pipefail`` are enabled after the preceding
        ``set`` invocations, applied in order.

    Examples
    --------
    >>> shell_states("set +e\\nset -e\\n", pipefail=False)
    (True, False)
    >>> shell_states("set +e\\n", pipefail=True)
    (False, True)
    >>> shell_states("set +o pipefail\\nset -o pipefail\\n", pipefail=True)
    (True, True)
    >>> shell_states("set -euxo pipefail\\n", pipefail=False)
    (True, True)
    >>> shell_states("set +o pipefail\\n", pipefail=True)
    (True, False)
    """
    options = itertools.chain.from_iterable(
        _options(match.group(1).split()) for match in SET_COMMAND.finditer(before)
    )
    state = (True, pipefail)
    for token, name in options:
        state = _apply(state, token, name)
    return state


def _options(words: list[str]) -> typ.Iterator[tuple[str, str | None]]:
    """Yield each ``set`` option token and the option name that follows it.

    Examples
    --------
    >>> list(_options(["set", "-euo", "pipefail", "x"]))
    [('-euo', 'pipefail')]
    """
    index = 0
    while index < len(words):
        token = words[index]
        if SET_OPTION.fullmatch(token) is None:
            index += 1
            continue
        name = _option_name(words, index, token)
        yield token, name
        index += 2 if name is not None else 1


def _option_name(
    words: list[str], index: int, token: str
) -> str | None:
    """Return the option name consumed by *token*, if it takes one."""
    if "o" in token[1:] and index + 1 < len(words):
        return words[index + 1]
    return None


def _apply(
    state: tuple[bool, bool], token: str, name: str | None
) -> tuple[bool, bool]:
    """Apply one ``-x``/``+x`` token and optional named option to *state*."""
    errexit, pipefail = state
    sign_on = token[0] != "+"
    if "e" in token[1:] or name == "errexit":
        errexit = sign_on
    if name == "pipefail":
        pipefail = sign_on
    return errexit, pipefail
