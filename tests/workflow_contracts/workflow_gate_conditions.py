"""Which workflow conditions prove a job or step actually runs.

`windows_complexity_gate` and `windows_complexity_gate_rules` must not treat
"not known to be disabled" as "established to run". This module evaluates the
conditions GitHub Actions itself can decide from constants and matrix cells:
boolean literals, constant comparisons under GitHub's case-insensitive loose
equality, and conjunctions of ``matrix.<key> ==|!= '<value>'`` tests. Anything
else is not positive execution evidence.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ

#: One literal operand of a GitHub expression.
_LITERAL = r"(?:-?\d+(?:\.\d+)?|true|false|null|'[^']*'|\"[^\"]*\")"

#: A comparison of two constant literals.
_CONSTANT_COMPARISON: typ.Final[re.Pattern[str]] = re.compile(
    rf"^\s*({_LITERAL})\s*(==|!=)\s*({_LITERAL})\s*$", re.IGNORECASE
)

#: One clause of a supported matrix condition.
_MATRIX_CLAUSE: typ.Final[re.Pattern[str]] = re.compile(
    r"^\s*matrix\.([A-Za-z0-9_-]+)\s*(==|!=)\s*'([^']*)'\s*$"
)

#: A bare boolean true literal standing alone as a condition.
_TRUE_LITERAL: typ.Final[re.Pattern[str]] = re.compile(r"^\s*true\s*$", re.IGNORECASE)

#: A strict decimal number, as GitHub parses strings when coercing.
_NUMBER: typ.Final[re.Pattern[str]] = re.compile(r"^-?\d+(?:\.\d+)?$")


def _condition_text(condition: object) -> str:
    """Return *condition* with an enclosing ``${{ ... }}`` removed."""
    text = str(condition).strip()
    if text.startswith("${{") and text.endswith("}}"):
        text = text[3:-2].strip()
    return text


def is_execution_evidence(entry: typ.Mapping[str, object]) -> bool:
    """Report whether a job's or step's condition proves it can run.

    An absent condition, a true YAML boolean, or a constant expression GitHub
    evaluates as true is evidence. A false constant, an unsupported expression
    such as a matrix guard without a leg, or an expression this reader cannot
    decide is not evidence.

    Parameters
    ----------
    entry : Mapping
        A parsed workflow job or step.

    Returns
    -------
    bool
        Whether the entry has no condition, or a condition this reader can
        show is true.

    Examples
    --------
    >>> is_execution_evidence({})
    True
    >>> is_execution_evidence({"if": "${{ 1 == 2 }}"})
    False
    >>> is_execution_evidence({"if": "${{ 1 == 1 }}"})
    True
    >>> is_execution_evidence({"if": "${{ 'Hello' != 'hello' }}"})
    False
    >>> is_execution_evidence({"if": "${{ 1 != true }}"})
    False
    >>> is_execution_evidence({"if": "${{ matrix.platform == 'linux' }}"})
    False
    """
    condition = entry.get("if")
    if condition is None or isinstance(condition, bool):
        return condition is None or condition
    return _constant_truth(_condition_text(condition))


def step_execution_evidence(
    step: typ.Mapping[str, object], cell: typ.Mapping[str, str]
) -> bool:
    """Report whether *step* is proved to run on the matrix *cell*.

    Parameters
    ----------
    step : Mapping
        A parsed workflow step.
    cell : Mapping
        The matrix values of the leg being judged.

    Returns
    -------
    bool
        Whether the step is unconditionally enabled or its condition is
        evaluated true for this cell.

    Examples
    --------
    >>> step_execution_evidence({}, {})
    True
    >>> step_execution_evidence({"if": "${{ 1 == 0 }}"}, {})
    False
    >>> step_execution_evidence(
    ...     {"if": "${{ matrix.platform == 'linux' }}"}, {"platform": "linux"}
    ... )
    True
    >>> step_execution_evidence(
    ...     {"if": "${{ matrix.platform == 'windows' }}"}, {"platform": "linux"}
    ... )
    False
    >>> step_execution_evidence({"if": "${{ always() }}"}, {})
    False
    """
    condition = step.get("if")
    if condition is None or isinstance(condition, bool):
        return condition is None or condition
    text = _condition_text(condition)
    matrix = _matrix_holds(text, cell)
    if matrix is not None:
        return matrix
    return _constant_truth(text)


def _matrix_holds(text: str, cell: typ.Mapping[str, str]) -> bool | None:
    """Evaluate a matrix conjunction, or return None when unsupported."""
    clauses = text.split("&&")
    terms: list[tuple[str, str, str]] = []
    for clause in clauses:
        match = _MATRIX_CLAUSE.match(clause)
        if match is None:
            return None
        key, operator, value = match.groups()
        if key not in cell:
            return None
        terms.append((cell[key], operator, value))
    if not terms:
        return None
    return all(_matrix_term(actual, operator, value) for actual, operator, value in terms)


def _matrix_term(actual: str, operator: str, value: str) -> bool:
    """Evaluate one matrix comparison; GitHub string equality ignores case."""
    matches = actual.casefold() == value.casefold()
    return (operator == "==") == matches


def _constant_truth(text: str) -> bool:
    """Evaluate a constant expression; unsupported forms are not evidence."""
    if _TRUE_LITERAL.match(text):
        return True
    match = _CONSTANT_COMPARISON.match(text)
    if match is None:
        return False
    left, operator, right = match.groups()
    equal = _github_equal(_operand(left), _operand(right))
    return equal if operator == "==" else not equal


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


def _github_equal(
    left: tuple[str, object], right: tuple[str, object]
) -> bool:
    """Compare two operands using GitHub's case-insensitive loose equality."""
    if left[0] == right[0] == "string":
        return str(left[1]).casefold() == str(right[1]).casefold()
    if left[0] == right[0] == "boolean":
        return left[1] == right[1]
    if left[0] == right[0] == "null":
        return True
    if left[0] == right[0] == "number":
        return left[1] == right[1]
    first = _as_number(left)
    second = _as_number(right)
    return first is not None and second is not None and first == second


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
    if _NUMBER.match(text):
        return float(text)
    return None


def is_failure_tolerant(entry: dict[str, object]) -> bool:
    """Report whether a job or step lets a failure pass.

    `continue-on-error` may be a boolean or an expression; any value that is
    not a definite false is treated as tolerance, because the safe reading
    for a contract that demands an enforcing gate is that an unreadable
    setting might excuse the failure.

    Parameters
    ----------
    entry : dict
        A parsed workflow job or step.

    Returns
    -------
    bool
        Whether the entry can swallow a failure.

    Examples
    --------
    >>> is_failure_tolerant({"run": "make lint"})
    False
    >>> is_failure_tolerant({"run": "make lint", "continue-on-error": True})
    True
    >>> is_failure_tolerant({"run": "make lint", "continue-on-error": False})
    False
    >>> is_failure_tolerant({"continue-on-error": "${{ matrix.advisory }}"})
    True
    """
    setting = entry.get("continue-on-error")
    if setting is None:
        return False
    return setting is not False
