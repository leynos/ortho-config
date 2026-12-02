"""Assertion helpers for the duration and budget readings.

The collected properties in ``timeout_budget_properties_test.py`` keep their
names, decorators and docstrings; the arithmetic they assert lives here. Two
groups are owned by this module:

- the duration checks, which pin the independent ``UNITS`` oracle, the
  fractional and summed spellings, the refusals and the preserved ``Overflow``
  cause;
- the budget checks, which pin the largest per-test allowance, the grace
  period and termination allowance, the whole-run budget, the coverage
  ceiling and the whitespace class.

The helpers import ``seconds``, ``NextestConfigurationError``, ``Overflow``,
``_WHITESPACE_CHARS`` and the budget functions from the modules that own them,
so a rename there fails here rather than silently passing.

The module names no ``test_*`` functions and holds no doctest examples.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re

import pytest
from nextest_budgets import (
    NextestConfigurationError,
    UnboundedTestError,
    global_timeout,
    grace_period,
    largest_test_allowance,
    seconds,
    termination_allowance,
)
from nextest_durations import _WHITESPACE_CHARS
from nextest_units import Overflow
from timeout_budgets import (
    CEILING_MARGIN_SECONDS,
    NEXTEST_DEFAULT_GRACE_PERIOD_SECONDS,
    TERMINATION_SAFETY_MARGIN_SECONDS,
    required_ceiling,
)
from timeout_property_oracle import UNITS, document


def check_every_unit_scales_its_value(value: int, unit: str) -> None:
    """Assert a duration is its number times the length of its unit."""
    assert seconds(f"{value}{unit}") == pytest.approx(value * UNITS[unit]), (
        f"{value}{unit} must scale by the length of its unit"
    )


def check_a_fractional_value_scales_its_unit(
    whole: int, fraction: int, unit: str
) -> None:
    """Assert a fractional value scales by its unit."""
    written = f"{whole}.{fraction}"
    assert seconds(f"{written}{unit}") == pytest.approx(
        float(written) * UNITS[unit]
    ), f"{written}{unit} must scale its fractional value by the unit"


def check_a_sequence_of_components_sums_to_its_parts(
    components: list[tuple[int, int, str]], separators: list[str]
) -> None:
    """Assert a duration reads as the sum of its components."""
    written = "".join(
        f"{whole}.{fraction}{unit}{separator}"
        for (whole, fraction, unit), separator in zip(components, separators)
    )
    expected = sum(
        float(f"{whole}.{fraction}") * UNITS[unit]
        for whole, fraction, unit in components
    )
    assert seconds(written) == pytest.approx(expected), (
        f"{written!r} must read as the sum of its components"
    )


def check_a_duration_nextest_accepts_is_read_rather_than_refused(
    duration: str, expected: float
) -> None:
    """Assert a spelling nextest loads is read as the expected seconds."""
    assert seconds(duration) == pytest.approx(expected), (
        f"{duration!r} must read as {expected} seconds"
    )


def check_an_unreadable_duration_is_refused(duration: str) -> None:
    """Assert a spelling nextest rejects does not become a number."""
    with pytest.raises(NextestConfigurationError):
        seconds(duration)


def check_a_refusal_names_the_arithmetic_that_produced_it() -> None:
    """Assert the overflow that refused a component survives the translation."""
    with pytest.raises(NextestConfigurationError) as refusal:
        seconds("1.0ns")
    assert isinstance(refusal.value.__cause__, Overflow), (
        "the parser failure is the cause of the refusal, not a detail to drop"
    )


def check_the_largest_budget_is_the_largest_product(
    budgets: list[tuple[int, str, int]],
) -> None:
    """Assert every slow-timeout counts as its period times its multiplier."""
    config = document(
        *(
            f'slow-timeout = {{ period = "{value}{unit}", terminate-after = {times} }}'
            for value, unit, times in budgets
        )
    )
    expected = max(value * UNITS[unit] * times for value, unit, times in budgets)
    assert largest_test_allowance(config) == pytest.approx(expected), (
        "the largest budget is the largest period times its own multiplier"
    )


def check_the_termination_allowance_tracks_the_largest_grace_period(
    periods: list[tuple[int, str]],
) -> None:
    """Assert the allowance is the largest grace period plus the margin."""
    config = document(
        *(
            f'slow-timeout = {{ period = "1s", terminate-after = 1, '
            f'grace-period = "{value}{unit}" }}'
            for value, unit in periods
        )
    )
    largest = max(value * UNITS[unit] for value, unit in periods)
    assert grace_period(config) == pytest.approx(largest), (
        "the largest configured grace period governs"
    )
    assert termination_allowance(config) == pytest.approx(
        largest + TERMINATION_SAFETY_MARGIN_SECONDS
    ), "the allowance is the grace period plus the margin, not the larger"


def check_an_unconfigured_grace_period_falls_back_to_nextest_s_default(
    periods: list[tuple[int, str]], profile: str
) -> None:
    """Assert an absent grace period falls back to nextest's default."""
    config = document(
        *(
            f'slow-timeout = {{ period = "{value}{unit}", terminate-after = 1 }}'
            for value, unit in periods
        ),
        profile=profile,
    )
    assert grace_period(config) == pytest.approx(
        NEXTEST_DEFAULT_GRACE_PERIOD_SECONDS
    ), "an absent grace period must fall back to nextest's default"


def check_a_slow_timeout_that_never_terminates_is_refused(table: str) -> None:
    """Assert a slow-timeout without terminate-after is refused."""
    with pytest.raises(UnboundedTestError, match=r"terminate-after"):
        largest_test_allowance(document(table))


def check_a_configuration_with_no_readable_budget_is_refused(config: str) -> None:
    """Assert a configuration with no readable budget is refused."""
    with pytest.raises(NextestConfigurationError):
        largest_test_allowance(config)


def check_the_whole_run_budget_is_read_or_reported_absent(
    config: str, expected: float | None
) -> None:
    """Assert the whole-run budget is read, or reported absent."""
    result = global_timeout(config)
    if expected is None:
        assert result is None, f"{config!r} sets no global-timeout"
    else:
        assert result == pytest.approx(expected), f"{config!r} sets {expected}s"


def check_the_required_ceiling_is_monotone_in_every_term(
    budgets: list[float], allowance: float
) -> None:
    """Assert the required ceiling is monotone in every term."""
    required = required_ceiling(budgets, allowance)
    assert required == pytest.approx(
        sum(budgets) + allowance + CEILING_MARGIN_SECONDS
    ), "the requirement is the watchdogs, the allowance, and the margin"
    assert required >= sum(budgets) + allowance, (
        "the requirement can never fall below the work it has to contain"
    )
    assert required_ceiling([*budgets, 60.0], allowance) > required, (
        "adding a watchdog must raise the requirement"
    )


def check_the_whitespace_class_is_rusts_and_not_pythons() -> None:
    """Assert the reader's whitespace class differs from Python's exactly by the C0 separators."""
    ours = set(_WHITESPACE_CHARS)
    pythons = {chr(cp) for cp in range(0x110000) if re.match(r"\s", chr(cp))}
    separators = {"\u001c", "\u001d", "\u001e", "\u001f"}
    assert pythons - ours == separators, (
        "Python's whitespace exceeds this reader's by something other than "
        f"the four C0 separators: {sorted(pythons - ours - separators)!r}"
    )
    assert not ours - pythons, (
        "this reader treats as whitespace something Python does not: "
        f"{sorted(ours - pythons)!r}"
    )


def check_the_digit_join_drops_every_whitespace_the_class_allows(
    spelling: str,
) -> None:
    """Assert the digit join reads a spaced number as ten seconds."""
    assert seconds(spelling) == 10.0
