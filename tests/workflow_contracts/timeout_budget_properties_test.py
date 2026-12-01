"""Unit and property coverage for the timeout readings.

The ordering contract compares four numbers, and its assertions over the
repository's own workflows are satisfied by several plausibly wrong
readings. Every ceiling here sits well above its requirement, so a
missing term in the derivation changes nothing observable; the two
coverage steps always carry the same watchdog, so a reading that took
one of them would agree with a correct one.

These tests drive the readings with synthetic workflows and synthetic
nextest configurations instead, where a wrong reading has nowhere to
hide, and they fix the error paths so a malformed input is refused
rather than turned into a plausible number.
"""

from __future__ import annotations

import typing as typ

import pytest
from hypothesis import given
from hypothesis import strategies as st

import timeout_budget_checks as budget_checks
import timeout_coverage_checks as coverage_checks
import timeout_duration_cases as duration_cases
import timeout_property_oracle as oracle

if typ.TYPE_CHECKING:
    import pathlib


@given(value=oracle.whole_numbers, unit=oracle.units)
def test_every_unit_scales_its_value(value: int, unit: str) -> None:
    """A duration is its number times the length of its unit.

    The unit table decides every comparison the contract makes, so a
    single wrong entry would leave each of them an inequality between
    two plausible numbers rather than a check.
    """
    budget_checks.check_every_unit_scales_its_value(value, unit)


@given(whole=oracle.whole_numbers, fraction=oracle.fractional_parts, unit=oracle.fractional_units)
def test_a_fractional_value_scales_its_unit(
    whole: int, fraction: int, unit: str
) -> None:
    """A fractional value scales by its unit, as humantime reads it.

    An earlier reader took one value and one short unit, so `1.5m` was
    read only by accident of its shape and `2h 37m` was refused. nextest
    loads both, and a contract that refuses configuration the runner
    accepts fails a correct file and blames the file for it.

    The units are those a three-digit fraction can be written against.
    humantime counts in whole nanoseconds, so a fraction of a nanosecond
    is not a duration at all and is asserted as a refusal instead.
    """
    budget_checks.check_a_fractional_value_scales_its_unit(whole, fraction, unit)


@given(
    components=st.lists(
        st.tuples(oracle.whole_numbers, oracle.fractional_parts, oracle.fractional_units),
        min_size=1,
        max_size=6,
    ),
    separators=st.lists(st.sampled_from(["", " ", "  "]), min_size=6, max_size=6),
)
def test_a_sequence_of_components_sums_to_its_parts(
    components: list[tuple[int, int, str]], separators: list[str]
) -> None:
    """humantime sums a sequence, and the reader must sum the same one.

    This is the invariant underneath the fixed spellings: however many
    components a duration carries, whatever their units, and whether or
    not they are spaced apart, the reading is the sum of the components
    read separately. A reader that stopped at the first component would
    satisfy every fixed case whose total happened to survive.
    """
    budget_checks.check_a_sequence_of_components_sums_to_its_parts(components, separators)


@pytest.mark.parametrize(("duration", "expected"), duration_cases.ACCEPTED_DURATIONS)
def test_a_duration_nextest_accepts_is_read_rather_than_refused(
    duration: str, expected: float
) -> None:
    """The spellings a configuration is likely to carry are all read.

    The reader used to take one value and one of four short units, so
    `2h 37m`, `300 sec` and `30d` were each refused as malformed while
    nextest loads all three. Two of them sat in the refusal list above,
    asserting the reader's own limitation as though it were the file's
    fault.
    """
    budget_checks.check_a_duration_nextest_accepts_is_read_rather_than_refused(duration, expected)


@pytest.mark.parametrize("duration", duration_cases.REFUSED_DURATIONS)
def test_an_unreadable_duration_is_refused(duration: str) -> None:
    r"""A duration nextest would reject must not become a number.

    Returning something plausible would put a comparison against a
    budget nextest never applies, and the contract would pass while the
    ordering it claims to hold did not. Each spelling here was refused
    by humantime 2.3.0, which is what the lockfile of the pinned
    cargo-nextest release resolves, when the cases were run through that
    parser; `300 sec` and `30d` used to sit in this list and are
    configuration nextest loads. The bare zero is the sharpest case:
    humantime special-cases the exact text before reading a character,
    so a reader that stripped whitespace before comparing would accept
    `" 0 "`, which nextest rejects.

    One case leaves the parser by a different door. Two half-seconds on
    top of the largest whole second reach exactly a billion nanoseconds,
    which humantime's carry declines to move and `Duration::new` then
    moves regardless, panicking on the overflow. humantime returns no
    error for that text because it never returns at all, so nextest
    cannot load it either way, and a reader carrying only past a
    complete second would report a duration for it. One nanosecond
    short of that carry is the largest duration humantime does hold,
    and it sits in the acceptance cases as the other half of the pair.

    The two runs of Unicode digits are the reader's own width rather
    than the parser's. Python's `\d` matches every Unicode decimal
    digit and `int` reads them, so both spellings were three hundred
    seconds here; humantime compares against `'0'..='9'` and refuses
    them, reporting "expected number at 0" for the run that opens with
    one and "invalid character at 1" for the run that does not. The
    mixed spelling is the sharper of the two, because a reader that
    checked only its first character would still accept it.

    The nanosecond accumulator has a ceiling of its own, and it is not
    the seconds' one. humantime's `add_current` opens with
    `(out.subsec_nanos() as u64).add(nsec)?`, before any carry, so the
    remainder held so far plus this component's nanoseconds must fit a
    `u64` by itself: two values of `u64::MAX` nanoseconds carry the
    first to 18,446,744,073 seconds and then overflow on the second. The
    duration they name, about 36.9 billion seconds, is far below the
    seconds ceiling, so a reader summing into Python's unbounded integer
    and checking only the seconds afterwards finds nothing wrong and
    reports a duration nextest will not start under.
    """
    budget_checks.check_an_unreadable_duration_is_refused(duration)


def test_a_refusal_names_the_arithmetic_that_produced_it() -> None:
    """The overflow that refused a component survives the translation.

    `NextestConfigurationError` says which configuration is at fault;
    `Overflow` says which of humantime's checked operations declined.
    The message names all three rules in one sentence, so on its own a
    traceback cannot separate a literal past the `u64` from a
    multiplication that left it from a division with a remainder.
    Suppressing the cause throws that away.
    """
    budget_checks.check_a_refusal_names_the_arithmetic_that_produced_it()


@given(
    budgets=st.lists(
        st.tuples(oracle.whole_numbers, oracle.units, oracle.multipliers), min_size=1, max_size=8
    )
)
def test_the_largest_budget_is_the_largest_product(
    budgets: list[tuple[int, str, int]],
) -> None:
    """Every `slow-timeout` counts, and each counts as a product.

    A reading that took the first entry, or the largest period without
    its multiplier, agrees with a correct one whenever the two happen to
    coincide. Over generated configurations they stop coinciding.
    """
    budget_checks.check_the_largest_budget_is_the_largest_product(budgets)


@given(periods=st.lists(st.tuples(oracle.whole_numbers, oracle.units), min_size=1, max_size=6))
def test_the_termination_allowance_tracks_the_largest_grace_period(
    periods: list[tuple[int, str]],
) -> None:
    """The allowance is the largest grace period plus the fixed margin."""
    budget_checks.check_the_termination_allowance_tracks_the_largest_grace_period(periods)


@given(
    periods=st.lists(st.tuples(oracle.whole_numbers, oracle.units), min_size=1, max_size=6),
    profile=st.sampled_from(["default", "ci"]),
)
def test_an_unconfigured_grace_period_falls_back_to_nextest_s_default(
    periods: list[tuple[int, str]], profile: str
) -> None:
    """Assuming zero would understate what nextest needs to stop a run."""
    budget_checks.check_an_unconfigured_grace_period_falls_back_to_nextest_s_default(
        periods, profile
    )


@pytest.mark.parametrize("table", duration_cases.UNBOUNDED_TIMEOUT_TABLES)
def test_a_slow_timeout_that_never_terminates_is_refused(table: str) -> None:
    """`terminate-after` is optional, and without it nothing is bounded.

    nextest marks the test slow, warns once per period, and lets it run
    on. Reading such a configuration as a period-long budget would put a
    number on the tier that is missing. Every table in
    `.config/nextest.toml` sets it explicitly, so nothing here relies on
    the looser reading.
    """
    budget_checks.check_a_slow_timeout_that_never_terminates_is_refused(table)


@pytest.mark.parametrize("config", duration_cases.NO_READABLE_BUDGET_CONFIGS)
def test_a_configuration_with_no_readable_budget_is_refused(config: str) -> None:
    """Returning zero would make every whole-run budget look comfortable.

    The last two cases are what parsing buys. A key at the root of the
    document is in no profile, and a commented-out one is not
    configuration at all; a text match counted both.
    """
    budget_checks.check_a_configuration_with_no_readable_budget_is_refused(config)


@pytest.mark.parametrize(("config", "expected"), duration_cases.GLOBAL_TIMEOUT_CASES)
def test_the_whole_run_budget_is_read_or_reported_absent(
    config: str, expected: float | None
) -> None:
    """Tier two is absent here, so both branches need proving.

    The contract skips its ordering assertion when the budget is absent.
    If the reading returned a number for a commented-out line, that skip
    would become a comparison against a budget nextest never applies.
    """
    budget_checks.check_the_whole_run_budget_is_read_or_reported_absent(config, expected)


@given(budgets=oracle.ceiling_budgets, allowance=oracle.ceiling_allowance)
def test_the_required_ceiling_is_monotone_in_every_term(
    budgets: list[float], allowance: float
) -> None:
    """More watchdogs, or more work outside them, can only ask for more.

    A derivation that took the largest watchdog rather than their sum,
    or dropped the allowance, would still be an increasing function of
    something, so this pairs the shape with the exact value below.
    """
    budget_checks.check_the_required_ceiling_is_monotone_in_every_term(budgets, allowance)


def test_a_job_is_read_from_a_synthetic_workflow() -> None:
    """The reading is driven without touching the repository."""
    coverage_checks.check_a_job_is_read_from_a_synthetic_workflow()


def test_a_step_declaring_the_watchdog_empty_overrides_its_job() -> None:
    """A blank is a declaration, and the innermost one wins.

    GitHub takes the most specific declaration of an environment
    variable, and an empty string is a declaration: a step setting the
    watchdog to "" hands the process an empty value, not the job's
    1,800. A reader that skips blanks and carries on outward credits the
    lane with a budget nothing enforces, and the ordering assertion then
    passes over a ceiling that does not exist.
    """
    coverage_checks.check_a_step_declaring_the_watchdog_empty_overrides_its_job()


def test_a_job_without_a_ceiling_reads_as_none_rather_than_absent() -> None:
    """An absent entry would make the ceiling assertion skip the lane.

    That is the failure this contract exists to prevent, so a missing
    ceiling has to survive the reading as `None` rather than dropping
    the job from the list.
    """
    coverage_checks.check_a_job_without_a_ceiling_reads_as_none_rather_than_absent()


def test_a_step_without_a_watchdog_reads_as_none_rather_than_absent() -> None:
    """The same argument, one tier in.

    A lane that lost its watchdog override silently takes the action's
    1,800 s default, so the reading has to show `None` rather than
    omitting the step and shrinking the requirement.
    """
    coverage_checks.check_a_step_without_a_watchdog_reads_as_none_rather_than_absent()


@pytest.mark.parametrize("document", coverage_checks.MALFORMED_OR_UNRELATED_DOCUMENTS)
def test_a_malformed_or_unrelated_workflow_yields_no_job(
    document: dict[str, object],
) -> None:
    """A shape the reading does not expect must not become a job.

    Raising here would fail the whole contract on an unrelated workflow;
    inventing a job would assert budgets nobody wrote.
    """
    coverage_checks.check_a_malformed_or_unrelated_workflow_yields_no_job(document)


@pytest.mark.parametrize("document", coverage_checks.MALFORMED_JOBS_CONTAINERS, ids=str)
def test_a_malformed_jobs_container_yields_no_lane(
    document: dict[str, object],
) -> None:
    """A shape the reading does not expect is not a coverage lane.

    A non-empty scalar reaches `.items()` and raises, which fails the
    whole contract on a workflow that has nothing to do with coverage.
    Reporting no lane is the honest answer: the document declares none
    that this contract can see, and a workflow that will not parse is
    the loader's business rather than the budgets'.
    """
    coverage_checks.check_a_malformed_jobs_container_yields_no_lane(document)


@pytest.mark.parametrize(("ceiling", "expected"), coverage_checks.UNREADABLE_CEILINGS)
def test_an_unreadable_ceiling_reads_as_absent(
    ceiling: object, expected: float | None
) -> None:
    """A ceiling that is not a number of minutes is not a ceiling.

    Converting it directly raised during collection, so a workflow with
    a mistyped `timeout-minutes` failed the contract with a Python
    fault rather than with the assertion that the job declares no
    usable ceiling. Reading it as absent puts the failure where a
    maintainer can act on it.

    `timeout-minutes` is a positive whole number of minutes, so the
    values that convert cleanly but GitHub refuses are read as absent
    too. A quoted `"135"` and a fractional `164.5` would otherwise
    satisfy the ceiling arithmetic for a job GitHub never starts, and
    zero or a negative would describe a ceiling no job can fit inside.
    """
    coverage_checks.check_an_unreadable_ceiling_reads_as_absent(ceiling, expected)


@pytest.mark.parametrize("environment", coverage_checks.MALFORMED_ENVIRONMENTS)
def test_a_malformed_environment_reads_as_setting_nothing(
    environment: object,
) -> None:
    """An `env` that is not a mapping sets no watchdog.

    Raising here would fail the contract on the shape of an unrelated
    field; inventing a budget would certify a lane nobody bounded.
    """
    coverage_checks.check_a_malformed_environment_reads_as_setting_nothing(environment)


def test_the_acquisition_reads_both_extensions_and_nothing_else(
    tmp_path: pathlib.Path,
) -> None:
    """GitHub accepts `.yaml` as readily as `.yml`, and neither is prose.

    Scanning one extension would let a coverage lane in the other escape
    every assertion this contract makes without failing anything, and
    parsing every file in the directory would hand the reading a
    document out of a note nobody meant as a workflow. The acquisition
    is asserted in its own right here, against a directory this
    repository does not have, because the two lanes it does have cannot
    tell either mistake from correct behaviour.
    """
    coverage_checks.check_the_acquisition_reads_both_extensions_and_nothing_else(tmp_path)


def test_the_whitespace_class_is_rusts_and_not_pythons() -> None:
    """Pin the class in both directions, over the whole of Unicode.

    Rust's ``char::is_whitespace`` is the Unicode White_Space property.
    Python's ``\\s`` is that property plus U+001C to U+001F, the file,
    group, record and unit separators, and ``str.strip`` and
    ``str.split`` carry the same excess. A reader spelling its whitespace
    ``\\s`` skips a separator wherever it skips a space, and reports a
    budget for a configuration nextest refuses at startup.

    Both directions are asserted. The excess is what the refusal cases
    above catch; the deficit is not, and a class that had lost a genuine
    space would make this reader refuse configurations nextest loads,
    which is the opposite failure and equally wrong. Pinning both means
    a change to either language's notion of whitespace fails here rather
    than in a runner months later.
    """
    budget_checks.check_the_whitespace_class_is_rusts_and_not_pythons()


@pytest.mark.parametrize("spelling", duration_cases.WHITESPACE_SPELLINGS)
def test_the_digit_join_drops_every_whitespace_the_class_allows(spelling: str) -> None:
    """Exercise the join through the widest whitespace the class allows.

    The digits of a spaced number are joined after the pattern has
    matched, so while the pattern refuses a separator the join can never
    meet one, and no input through `seconds` can tell a correct join
    from `str.split`. The join is changed anyway, because a later
    widening of the pattern would turn a refusal into a silently
    different number, and a line nothing can reach is a line nothing
    proves. These three spellings do reach it.
    """
    budget_checks.check_the_digit_join_drops_every_whitespace_the_class_allows(spelling)