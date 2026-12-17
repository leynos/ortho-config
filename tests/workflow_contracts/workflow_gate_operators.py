"""Shell operators attached to a gate command in a workflow step.

A ``|| true`` masks the make command it follows, but one on an earlier command
does not, and a fallback inside a later parenthesised subshell is not attached
to the gate. The same scoping decides whether the gate command is piped, which
matters when the effective shell has no ``pipefail``.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ

#: A `||` fallback, which is only masking when it attaches to the make
#: command. `||=` is an assignment, not a fallback.
FALLBACK: typ.Final[re.Pattern[str]] = re.compile(r"\|\|(?!=)")

#: A pipe that is a pipeline separator rather than part of `||` or a
#: redirection such as `>&`.
PIPE: typ.Final[re.Pattern[str]] = re.compile(r"(?<![|&>])\|(?![|=])")

#: Operators and grouping characters that delimit a gate command's list.
GATE_OPERATOR: typ.Final[re.Pattern[str]] = re.compile(
    rf"{FALLBACK.pattern}|&&|[();\n]|{PIPE.pattern}"
)

#: How each grouping token changes the parenthesis depth.
_DEPTH_DELTA: typ.Final[dict[str, int]] = {"(": 1, ")": -1}


def gate_operators(code: str, start: int, end: int) -> tuple[bool, bool]:
    """Return whether a fallback or pipe attaches to the gate command.

    Parameters
    ----------
    code : str
        The unquoted script.
    start : int
        Where the make command begins.
    end : int
        Where the match ends.

    Returns
    -------
    tuple of bool
        Whether a fallback attaches to the command, and whether it is piped.

    Examples
    --------
    >>> gate_operators("echo a || true && make lint", 19, 28)
    (False, False)
    >>> gate_operators("make lint || true", 0, 9)
    (True, False)
    >>> gate_operators("make lint && (echo a || true)", 0, 9)
    (False, False)
    >>> gate_operators("make lint | tee out", 0, 9)
    (False, True)
    >>> gate_operators("make lint && echo | tee", 0, 9)
    (False, False)
    >>> gate_operators("make lint | tee out; echo done || true", 0, 9)
    (False, True)
    """
    scope = _command_scope(code, start, end)
    operators = _visible_operators(scope)
    return "||" in operators, _piped(operators)


def _command_scope(code: str, start: int, end: int) -> str:
    """Return the gate command's list ending at the next terminator.

    Parameters
    ----------
    code : str
        The unquoted script.
    start : int
        Where the make command begins.
    end : int
        Where the match ends.

    Returns
    -------
    str
        The text from *end* to a top-level `;` or newline.
    """
    gate_depth = code[:start].count("(") - code[:start].count(")")
    depth = gate_depth
    for match in GATE_OPERATOR.finditer(code, end):
        token = match.group()
        depth += _DEPTH_DELTA.get(token, 0)
        if depth <= gate_depth and token in {";", "\n"}:
            return code[end : match.start()]
    return code[end:]


def _visible_operators(scope: str) -> list[str]:
    """Return the list, pipe, and chain operators outside nested groups.

    Parameters
    ----------
    scope : str
        The gate command's list text.

    Returns
    -------
    list of str
        The `|`, `&&`, and `||` tokens at the gate's grouping level.
    """
    depth = 0
    visible: list[str] = []
    for match in GATE_OPERATOR.finditer(scope):
        token = match.group()
        depth += _DEPTH_DELTA.get(token, 0)
        if depth <= 0 and token in {"&&", "||", "|"}:
            visible.append(token)
    return visible


def _piped(operators: typ.Sequence[str]) -> bool:
    """Report whether a pipe precedes the first chain operator.

    Parameters
    ----------
    operators : sequence of str
        The operators at the gate's grouping level, in source order.

    Returns
    -------
    bool
        Whether the gate command itself feeds a pipeline stage.
    """
    for token in operators:
        if token == "|":
            return True
        if token in {"&&", "||"}:
            return False
    return False
