"""GitHub Actions equality for constant expression literals.

GitHub compares string literals case-insensitively and coerces unlike types
through loose numeric equality: ``null`` and ``false`` compare equal to ``0``,
``true`` to ``1``, and a numeric string to its number. Other mixed-type
comparisons are false. The workflow gate contracts need this model so a
condition such as ``${{ 'Hello' != 'hello' }}`` is not mistaken for execution
evidence even though Python would call it true.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ

#: A strict JSON numeric string, as GitHub parses when coercing.
_NUMBER: typ.Final[re.Pattern[str]] = re.compile(
    r"^-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?$"
)


def literal_equal(left: str, right: str) -> bool:
    """Compare two expression literal tokens the way GitHub Actions does.

    Parameters
    ----------
    left : str
        The left literal token, as written in the expression.
    right : str
        The right literal token, as written in the expression.

    Returns
    -------
    bool
        Whether GitHub considers the two literals equal.

    Examples
    --------
    >>> literal_equal("'Hello'", "'hello'")
    True
    >>> literal_equal("'Hello'", "'world'")
    False
    >>> literal_equal("1", "true")
    True
    >>> literal_equal("null", "0")
    True
    >>> literal_equal("'abc'", "0")
    False
    >>> literal_equal("'1e0'", "1")
    True
    >>> literal_equal("'1E+2'", "100")
    True
    """
    return _github_equal(_operand(left), _operand(right))


def _operand(token: str) -> tuple[str, object]:
    """Parse one literal operand into its GitHub type and value."""
    if token[0] in "'\"":
        return ("string", token[1:-1])
    lowered = token.lower()
    if lowered == "null":
        return ("null", None)
    if lowered in {"true", "false"}:
        return ("boolean", lowered == "true")
    return ("number", float(token))


def _github_equal(left: tuple[str, object], right: tuple[str, object]) -> bool:
    """Compare two operands using GitHub's case-insensitive loose equality."""
    if left[0] == right[0]:
        return _same_type_equal(left, right)
    first = _as_number(left)
    second = _as_number(right)
    return first is not None and second is not None and first == second


def _same_type_equal(left: tuple[str, object], right: tuple[str, object]) -> bool:
    """Compare two operands that already share a GitHub type."""
    if left[0] == "string":
        return str(left[1]).casefold() == str(right[1]).casefold()
    return left[1] == right[1]


def _as_number(operand: tuple[str, object]) -> float | None:
    """Coerce one operand to a number, or return None for non-numeric text."""
    kind, value = operand
    if kind == "number":
        return typ.cast(float, value)
    if kind == "boolean":
        return 1.0 if value else 0.0
    if kind == "null":
        return 0.0
    text = str(value).strip()
    if text == "":
        return 0.0
    if not _NUMBER.match(text):
        return None
    return float(text)
