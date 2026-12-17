"""Detect a `github.*` value that can flow out of a ``runs-on`` expression.

Not every ``github.*`` reference in ``runs-on`` selects a runner: the build-test
job uses ``github.event.pull_request.head.repo.fork`` only as a condition that
chooses between matrix runners. A reference that is returned as the expression
value, as in ``github.event.pull_request.title || 'ubuntu-latest'``, can name
any runner label, so the leg is not Linux-only.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ

#: Tokens of the small expression subset considered here.
_TOKEN: typ.Final[re.Pattern[str]] = re.compile(
    r"\|\||&&|==|!=|!|[()]|'[^']*'|\"[^\"]*\"|[A-Za-z_][\w.-]*|-?\d+(?:\.\d+)?"
)


def selects_github_value(runs_on: str) -> bool:
    """Report whether *runs_on* can evaluate to a ``github.*`` value.

    Comparisons return a boolean and the left side of ``&&`` controls
    selection rather than becoming the result, so their github references
    cannot become a runner label. A github reference returned by the
    expression, directly or through ``||``, can.

    Parameters
    ----------
    runs_on : str
        A job's ``runs-on`` value.

    Returns
    -------
    bool
        Whether the expression may return a ``github.*`` value.

    Examples
    --------
    >>> selects_github_value("${{ github.event.pull_request.title || 'ubuntu-latest' }}")
    True
    >>> selects_github_value(
    ...     "${{ (github.event.pull_request.head.repo.fork"
    ...     " || github.event.pull_request.user.login == 'dependabot[bot]')"
    ...     " && matrix.fork-runner || matrix.runner }}"
    ... )
    False
    >>> selects_github_value("${{ github.event_name == 'pull_request' && matrix.runner }}")
    False
    >>> selects_github_value("${{ github.event.pull_request.title }}")
    True
    """
    text = _expression_body(runs_on)
    tokens = _tokenize(text)
    if tokens is None:
        return "github." in text
    origins, index = _parse_or(tokens, 0)
    if index != len(tokens):
        return "github." in text
    return origins


def _expression_body(runs_on: str) -> str:
    """Return the text inside ``${{ ... }}``, or *runs_on* as written."""
    text = runs_on.strip()
    if text.startswith("${{") and text.endswith("}}"):
        return text[3:-2]
    return text


def _tokenize(text: str) -> list[str] | None:
    """Split *text* into tokens, or return None on unrecognized text."""
    tokens: list[str] = []
    position = 0
    for match in _TOKEN.finditer(text):
        if text[position : match.start()].strip():
            return None
        tokens.append(match.group(0))
        position = match.end()
    if text[position:].strip():
        return None
    return tokens


def _parse_or(tokens: list[str], index: int) -> tuple[bool, int]:
    """Parse ``||``: either side may be returned, so union their flows."""
    left, index = _parse_and(tokens, index)
    while index < len(tokens) and tokens[index] == "||":
        right, index = _parse_and(tokens, index + 1)
        left = left or right
    return left, index


def _parse_and(tokens: list[str], index: int) -> tuple[bool, int]:
    """Parse ``&&``: only its right operand can become the result."""
    value, index = _parse_comparison(tokens, index)
    while index < len(tokens) and tokens[index] == "&&":
        value, index = _parse_comparison(tokens, index + 1)
    return value, index


def _parse_comparison(tokens: list[str], index: int) -> tuple[bool, int]:
    """Parse a comparison; its result is always a boolean."""
    left, index = _parse_primary(tokens, index)
    if index < len(tokens) and tokens[index] in {"==", "!="}:
        _, index = _parse_primary(tokens, index + 1)
        return False, index
    return left, index


def _parse_primary(tokens: list[str], index: int) -> tuple[bool, int]:
    """Parse parentheses, a github reference, or any other atom."""
    if index >= len(tokens):
        return False, index
    token = tokens[index]
    if token == "(":
        value, index = _parse_or(tokens, index + 1)
        if index < len(tokens) and tokens[index] == ")":
            return value, index + 1
        return False, index
    if token == "!":
        _, index = _parse_primary(tokens, index + 1)
        return False, index
    index += 1
    return token.startswith("github."), index
