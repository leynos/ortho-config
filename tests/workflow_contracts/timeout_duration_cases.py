"""Named duration and budget cases for the timeout readings.

The timeout properties in ``timeout_budget_properties_test.py`` mix generated
inputs with a corpus of fixed spellings. The corpus lives here so the
collector stays a declaration file:

- ``ACCEPTED_DURATIONS`` is the spellings a configuration is likely to carry
  and humantime reads, each with the number of seconds it names.
- ``REFUSED_DURATIONS`` is the spellings humantime 2.3.0 refuses, including
  the overflow and Unicode-digit cases the reading has to refuse rather than
  turn into a plausible number.
- ``UNBOUNDED_TIMEOUT_TABLES`` is the slow-timeout forms without
  ``terminate-after``.
- ``NO_READABLE_BUDGET_CONFIGS`` is the documents that declare no budget the
  reading can use.
- ``GLOBAL_TIMEOUT_CASES`` pairs a configuration with the whole-run budget it
  sets, or ``None`` when it sets none.
- ``WHITESPACE_SPELLINGS`` is the spaced-digit forms the join must read.

Every ID is preserved from the original table, because a collected node ID is
part of the contract's identity. The module names no ``test_*`` functions and
holds no doctest examples.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import typing as typ

import pytest

#: The spellings a configuration is likely to carry, with their lengths.
ACCEPTED_DURATIONS: typ.Final[list[typ.Any]] = [
    pytest.param("2h 37m", 9420.0, id="two-components-spaced"),
    pytest.param("2h37m", 9420.0, id="two-components-joined"),
    pytest.param("300 sec", 300.0, id="a-long-unit-spelling"),
    pytest.param("30d", 2592000.0, id="days"),
    pytest.param("1.5m", 90.0, id="a-fractional-value"),
    pytest.param(
        "1 . 5 m", 90.0, id="a-fractional-value-spaced-around-the-point"
    ),
    pytest.param("2wk", 1209600.0, id="the-short-week-spelling"),
    pytest.param("3yrs", 94672800.0, id="the-short-plural-year-spelling"),
    pytest.param("1\u00b5s", 1e-6, id="the-micro-sign-spelling"),
    pytest.param(
        "0", 0.0, id="the-bare-zero-humantime-reads-without-a-unit"
    ),
    pytest.param("1 0s", 10.0, id="whitespace-inside-the-number"),
    pytest.param("1 2 . 3 4 s", 12.34, id="whitespace-throughout-the-number"),
    pytest.param("1.999999999s", 1.999999999, id="nanosecond-precision"),
    pytest.param(
        "18446744073709551615s 999999999ns",
        18446744073709551615 + 0.999999999,
        id="the-largest-duration-humantime-holds",
    ),
    pytest.param(
        "0.5s 0.5s", 1.0, id="two-half-seconds-that-carry-to-one"
    ),
    pytest.param(
        "0.000001ms", 1e-9, id="a-fraction-that-lands-on-a-nanosecond"
    ),
    pytest.param(
        "0.25h", 900.0, id="a-fraction-of-an-hour-in-whole-seconds"
    ),
    pytest.param("0.5m", 30.0, id="a-fraction-of-a-minute"),
    pytest.param("0.5y", 15778800.0, id="a-fraction-of-a-year"),
]

#: The spellings humantime 2.3.0 refuses, each for the reason its ID names.
REFUSED_DURATIONS: typ.Final[list[typ.Any]] = [
    pytest.param("", id="empty"),
    pytest.param("300", id="no-unit"),
    pytest.param("s", id="no-value"),
    pytest.param("five minutes", id="words"),
    pytest.param("-30s", id="negative"),
    pytest.param(".5s", id="only-a-fractional-part"),
    pytest.param("5.s", id="a-missing-fractional-part"),
    pytest.param("1.5.5s", id="a-second-point"),
    pytest.param("1S", id="a-unit-whose-case-is-wrong"),
    pytest.param("00", id="a-zero-that-is-not-the-bare-one"),
    pytest.param(" 0 ", id="a-bare-zero-carrying-whitespace"),
    pytest.param("0 ", id="a-bare-zero-with-a-trailing-space"),
    pytest.param("0.0000000002s", id="below-one-nanosecond"),
    pytest.param("0.0000000015s", id="a-fraction-of-a-nanosecond"),
    pytest.param("0.5ns", id="half-a-nanosecond"),
    pytest.param(
        "18446744073709551616s",
        id="one-second-past-the-u64-humantime-accumulates-into",
    ),
    pytest.param(
        "1000000000000000000000ns",
        id="a-literal-past-the-u64-humantime-reads-it-into",
    ),
    pytest.param(
        "18446744073709551615s 1s",
        id="a-sum-past-the-u64-humantime-accumulates-into",
    ),
    pytest.param(
        "18446744073709551615s 500ms 500ms",
        id="a-carry-that-completes-a-second-past-the-u64",
    ),
    pytest.param("\u0663\u0660\u0660s", id="a-run-of-unicode-digits"),
    pytest.param(
        "3\u0660\u0660s", id="a-unicode-digit-after-an-ascii-one"
    ),
    pytest.param(
        "1\u001cs", id="a-file-separator-between-a-digit-and-its-unit"
    ),
    pytest.param("\u001c45m", id="a-file-separator-before-the-number"),
    pytest.param("45m\u001f", id="a-unit-separator-after-the-unit"),
    pytest.param("1\u001d0s", id="a-group-separator-inside-the-number"),
    pytest.param(
        "18446744073709551615ns 18446744073709551615ns",
        id="a-nanosecond-sum-past-the-u64-before-it-carries",
    ),
    pytest.param(
        "0.0000000004s 0.0000000006s",
        id="components-that-are-whole-only-together",
    ),
    pytest.param("1.0ns", id="a-whole-fraction-of-a-nanosecond"),
    pytest.param(
        "2.0ns", id="a-larger-whole-fraction-of-a-nanosecond"
    ),
    pytest.param(
        "0.000001h", id="an-hour-fraction-that-is-not-whole-seconds"
    ),
    pytest.param(
        "0.1000000000000000000s",
        id="a-fraction-whose-product-leaves-the-u64",
    ),
    pytest.param(
        "1.00000000000000000000s",
        id="a-fraction-whose-denominator-leaves-the-u64",
    ),
]

#: Slow-timeout forms that mark a test slow and never terminate it.
UNBOUNDED_TIMEOUT_TABLES: typ.Final[list[typ.Any]] = [
    pytest.param('slow-timeout = "2m"', id="a-bare-duration"),
    pytest.param(
        'slow-timeout = { period = "2m" }',
        id="a-table-without-terminate-after",
    ),
]

#: Documents that declare no budget the reading can use.
NO_READABLE_BUDGET_CONFIGS: typ.Final[list[typ.Any]] = [
    pytest.param("", id="empty"),
    pytest.param("[profile.default]\nfail-fast = false\n", id="no-slow-timeout"),
    pytest.param(
        'slow-timeout = { period = "30s", terminate-after = 1 }\n',
        id="outside-any-profile",
    ),
    pytest.param(
        '# slow-timeout = { period = "30s", terminate-after = 1 }\n',
        id="commented-out",
    ),
]

#: A configuration paired with the whole-run budget it sets, or ``None``.
GLOBAL_TIMEOUT_CASES: typ.Final[list[typ.Any]] = [
    pytest.param("", None, id="absent"),
    pytest.param(
        'global-timeout = "45m"', None, id="outside-any-profile"
    ),
    pytest.param(
        '[profile.default]\nglobal-timeout = "600s"\n',
        600.0,
        id="in-the-default",
    ),
    pytest.param(
        '[profile.ci]\nglobal-timeout = "600s"\n',
        None,
        id="another-profile",
    ),
    pytest.param(
        '[profile.default]\n# global-timeout = "45m"\n',
        None,
        id="commented-out-is-not-set",
    ),
]

#: The whitespace spellings the digit join must read as one number.
WHITESPACE_SPELLINGS: typ.Final[list[typ.Any]] = [
    pytest.param("1 0s", id="a-space"),
    pytest.param("1\u00a00s", id="a-no-break-space"),
    pytest.param("1\u20080s", id="a-punctuation-space"),
]
