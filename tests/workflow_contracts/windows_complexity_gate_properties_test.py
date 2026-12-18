"""Properties the gate contract's readers must hold for any input.

The readers in `windows_complexity_gate` decide whether a step can run, which
runner alternatives an expression names, and whether a job enforces the gate.
Their inputs are workflow text, which is open-ended: a condition can be any
expression, and a `runs-on` can name any runner. Example tests pin the shapes
the repository happens to use; these properties pin the rules those examples
are instances of.

The properties are deliberately weak where the reader is deliberately
conservative. A condition the reader cannot evaluate is treated as enabled,
because the safe reading for a contract that demands an enforcing gate is that
an unreadable setting might still run.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ

from hypothesis import given
from hypothesis import strategies as st
from windows_complexity_gate import (
    DISABLED_CONDITIONS,
    QUOTED_LITERAL,
    _is_compared_operand,
    _runner_alternatives,
    is_disabled,
)
from windows_complexity_gate_rules import gate_violations

#: Arbitrary workflow text, including the characters a condition is built from.
CONDITION_TEXT = st.text(alphabet="abc01 '\"{}!=&|$().-_", max_size=40)


@given(CONDITION_TEXT)
def test_an_absent_condition_is_never_disabled(text: str) -> None:
    """A step with no condition runs, whatever the surrounding text is.

    Only an explicit `if:` can disable a step, so the absence of the key is
    never a reason to skip one.
    """
    assert not is_disabled({"run": text}), "a step with no `if` must run"


@given(st.sampled_from(sorted(DISABLED_CONDITIONS)))
def test_every_constant_false_condition_is_disabled(condition: str) -> None:
    """Each spelling the set names skips the work GitHub would skip.

    GitHub evaluates `if:` as an expression, so the spellings differ in form
    but not in effect.
    """
    assert is_disabled({"if": condition}), f"{condition!r} must be disabled"


@given(st.booleans())
def test_a_boolean_condition_follows_its_value(value: bool) -> None:
    """A YAML boolean means what it says, and nothing else is inferred from it."""
    assert is_disabled({"if": value}) is not value, (
        f"a boolean condition {value} was read as {is_disabled({'if': value})}"
    )


@given(CONDITION_TEXT)
def test_an_unrecognised_condition_is_treated_as_enabled(text: str) -> None:
    """A condition the reader cannot evaluate must not excuse a skipped step.

    The alternative — treating unknown text as disabled — would let a contract
    pass over a step it never proved runs.
    """
    if text.strip().lower() in DISABLED_CONDITIONS:
        return
    assert not is_disabled({"if": text}), f"{text!r} must be treated as enabled"


@given(
    st.lists(
        st.sampled_from(
            [
                "matrix.runner",
                "'windows-latest'",
                "'ubuntu-latest'",
                "== 'pull_request'",
                "!= 'dependabot[bot]'",
                "||",
                "&&",
            ]
        ),
        max_size=8,
    )
)
def test_runner_alternatives_never_include_a_compared_occurrence(
    parts: typ.Sequence[str],
) -> None:
    """A quoted string a comparison introduces names an operand, not a runner.

    `github.event_name == 'pull_request'` contributes a literal that is not a
    runner; treating it as one would reject an otherwise Linux-only job. The
    property is about occurrences, not values: the same spelling may be a
    runner elsewhere in the expression, and then it must be reported.
    """
    expression = " ".join(parts)
    alternatives = _runner_alternatives(expression)
    for match in QUOTED_LITERAL.finditer(expression):
        compared = _is_compared_operand(expression, match.start())
        reported = match.group(1) in alternatives
        if compared:
            continue
        assert reported, (
            f"{expression!r} dropped the runner occurrence {match.group(1)!r}"
        )


@given(
    st.text(alphabet="abc-", min_size=1, max_size=8),
    st.text(alphabet="abc-", min_size=1, max_size=8),
)
def test_a_value_can_be_both_an_operand_and_a_runner(
    compared: str, runner: str
) -> None:
    """A spelling used as an operand keeps every later occurrence as a runner.

    The expression compares against one literal and may then select it. Only
    the occurrence the comparison introduces is an operand; dropping every
    occurrence of that value would hide a runner the leg can land on.
    """
    expression = f"inputs.x == '{compared}' && '{runner}' || '{compared}'"
    alternatives = _runner_alternatives(expression)
    assert alternatives == [runner, compared], (
        f"{expression!r} reported {alternatives}"
    )


@given(CONDITION_TEXT)
def test_a_compliant_job_never_reports_a_violation(text: str) -> None:
    """Extra unrelated step text cannot turn a compliant job into a violation.

    The rules read for specific commands, so arbitrary prose in other steps
    must not be mistaken for a gate that is present or missing.
    """
    job = {
        "runs-on": "ubuntu-latest",
        "steps": [
            {"name": "Install Whitaker", "uses": "leynos/shared-actions@abc"},
            {"name": "Provision", "run": "make install-whitaker-windows-target"},
            {"name": "Lint", "run": "make lint-whitaker-windows"},
            {"name": "Self-test", "run": "make check-windows-complexity-gate"},
            {"name": "Unrelated", "run": text},
        ],
    }
    assert gate_violations("gate", job) == [], (
        "an unrelated step must not create a violation"
    )


@given(st.text(alphabet="make lint ", max_size=30))
def test_a_job_without_the_pass_is_never_a_gate(text: str) -> None:
    """Prose that merely resembles a Make invocation is not the pass.

    The rules match the exact target name, so a step that spells something
    else — or spells the target inside a longer word — is not counted. This is
    what makes the real-file test's "at least one job runs the pass" assertion
    meaningful.
    """
    job = {"runs-on": "ubuntu-latest", "steps": [{"run": text}]}
    if re.search(r"\bmake lint-whitaker-windows\b", text):
        return
    assert gate_violations("gate", job) == [], "a job without the pass enforces nothing"