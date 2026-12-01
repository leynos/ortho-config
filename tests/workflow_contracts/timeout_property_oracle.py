"""The independent duration oracle and generated inputs for the timeout readings.

The timeout contract compares four numbers, and its assertions over the
repository's own workflows are satisfied by several plausibly wrong readings.
Every ceiling here sits well above its requirement, so a missing term in the
derivation changes nothing observable. These tests drive the readings with
synthetic workflows and synthetic nextest configurations instead, where a
wrong reading has nowhere to hide.

This module owns the inputs those properties share:

- ``UNITS`` is humantime's unit table written out again rather than imported
  from the reader under test. It is the one place where a single wrong entry
  would go unnoticed otherwise, because every comparison downstream would
  still be an inequality between two plausible numbers.
- The numeric strategies draw whole numbers, fractions and multipliers from
  the ranges the grammar accepts.
- ``document`` shapes a synthetic nextest configuration the way nextest reads
  one, with the profile's own table first and overrides after it.

The collected properties stay in ``timeout_budget_properties_test.py``.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import typing as typ

from hypothesis import strategies as st

#: Every unit spelling nextest accepts, with its length in seconds.
#: nextest deserializes durations with ``humantime_serde``, so this is
#: humantime's table, written out again rather than imported: the unit
#: table is the one place in the reading where a single wrong entry
#: would go unnoticed, because every comparison downstream would still
#: be an inequality between two plausible numbers. Measured against
#: humantime 2.3.0, which is what the lockfile of the pinned
#: cargo-nextest release resolves, by compiling that parser and running
#: every spelling through it. Case is significant,
#: ``m`` being minutes and ``M`` months.
UNITS: typ.Final[dict[str, float]] = {
    "nanos": 1e-9,
    "nsec": 1e-9,
    "ns": 1e-9,
    "usec": 1e-6,
    "us": 1e-6,
    "\u00b5s": 1e-6,
    "millis": 0.001,
    "msec": 0.001,
    "ms": 0.001,
    "seconds": 1.0,
    "second": 1.0,
    "secs": 1.0,
    "sec": 1.0,
    "s": 1.0,
    "minutes": 60.0,
    "minute": 60.0,
    "mins": 60.0,
    "min": 60.0,
    "m": 60.0,
    "hours": 3600.0,
    "hour": 3600.0,
    "hrs": 3600.0,
    "hr": 3600.0,
    "h": 3600.0,
    "days": 86400.0,
    "day": 86400.0,
    "d": 86400.0,
    "weeks": 604800.0,
    "week": 604800.0,
    "wks": 604800.0,
    "wk": 604800.0,
    "w": 604800.0,
    "months": 2630016.0,
    "month": 2630016.0,
    "M": 2630016.0,
    "years": 31557600.0,
    "year": 31557600.0,
    "yrs": 31557600.0,
    "yr": 31557600.0,
    "y": 31557600.0,
}

whole_numbers = st.integers(min_value=1, max_value=10_000)
fractional_parts = st.integers(min_value=0, max_value=999)
units = st.sampled_from(sorted(UNITS))

#: The units any three-digit fraction can be written against. humantime
#: converts a fraction differently either side of the hour: below it the
#: fraction becomes whole nanoseconds, at it and above it whole seconds,
#: and a fraction of a nanosecond is refused outright. So `1.1M` is not
#: a duration, because a tenth of a month is not a whole number of
#: seconds, and neither is `1.0ns`. Between the microsecond and the
#: minute the nanosecond scale divides by a thousand whatever the
#: numerator, so every three-digit fraction lands. The two excluded ends
#: are asserted by name instead, as acceptances where they land and
#: refusals where they do not.
fractional_units = st.sampled_from(
    sorted(
        unit
        for unit, length in UNITS.items()
        if 1e-6 <= length <= 60.0 and round(length * 1e9) % 1000 == 0
    )
)
multipliers = st.integers(min_value=1, max_value=20)

#: The inputs the coverage-ceiling property draws. Moved here beside the
#: other strategies, with their bounds unchanged.
ceiling_budgets = st.lists(st.floats(min_value=1.0, max_value=7200.0), max_size=4)
ceiling_allowance = st.floats(min_value=0.0, max_value=7200.0)


def document(*tables: str, profile: str = "default") -> str:
    """Return a nextest document declaring those slow-timeouts.

    The reading parses the file, so a configuration it is driven with
    has to be shaped the way nextest reads one: the first table is the
    profile's own and the rest are its overrides. A bare key at the root
    of the document is not configuration to nextest and is not read as
    any here either.

    Parameters
    ----------
    *tables : str
        The ``slow-timeout`` assignments, profile's own first.
    profile : str
        The profile to declare them under.

    Returns
    -------
    str
        A configuration document.
    """
    lines = [f"[profile.{profile}]"]
    if tables:
        lines.append(tables[0])
    for override in tables[1:]:
        lines += ["", f"[[profile.{profile}.overrides]]", override]
    return "\n".join(lines) + "\n"
