"""Synthetic workflows and checks for the coverage-lane reading.

The coverage lane is where the timeout ordering contract gets its numbers, so
the reading itself is driven with synthetic workflows rather than the
repository's own. This module owns:

- ``workflow``, the builder that returns one synthetic document containing one
  coverage job, with the step count, ceiling and watchdog chosen by the
  caller;
- the malformed and unrelated documents, job containers, ceilings and
  environments the reading must absorb without inventing a lane or a budget;
- the ``check_*`` helpers that assert the lane, watchdog, ceiling and
  acquisition readings.

The acquisition check reaches the filesystem through the ``tmp_path`` fixture
the collector passes in. The queries themselves remain filesystem-free:
``coverage_jobs_of`` takes documents and ``coverage_jobs_in`` composes the
acquisition with the query.

The module names no ``test_*`` functions and holds no doctest examples.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import pathlib
import typing as typ

import pytest
from coverage_lanes import coverage_jobs_in, coverage_jobs_of, workflow_documents
from timeout_budgets import COVERAGE_ACTION, WATCHDOG_VARIABLE

COVERAGE_STEP: typ.Final[str] = (
    "leynos/shared-actions/.github/actions/generate-coverage@abc123"
)


def workflow(
    *, steps: int = 2, ceiling: int | None = 135, watchdog: int | None = 1800
) -> dict[str, dict[str, object]]:
    """Return one synthetic workflow containing one coverage job."""
    job: dict[str, object] = {
        "steps": [
            {"name": f"cover {index}", "uses": COVERAGE_STEP} for index in range(steps)
        ]
    }
    if ceiling is not None:
        job["timeout-minutes"] = ceiling
    if watchdog is not None:
        job["env"] = {WATCHDOG_VARIABLE: watchdog}
    return {"jobs": {"build-test": job}}


#: Documents that declare no coverage job this contract can see.
MALFORMED_OR_UNRELATED_DOCUMENTS: typ.Final[list[typ.Any]] = [
    pytest.param({"jobs": {"build": "not a mapping"}}, id="a-job-that-is-a-scalar"),
    pytest.param({"jobs": {}}, id="no-jobs"),
    pytest.param({}, id="an-empty-document"),
    pytest.param({"jobs": {"build": {"steps": "not a list"}}}, id="steps-as-text"),
    pytest.param(
        {"jobs": {"build": {"steps": [{"run": "make test"}]}}},
        id="no-coverage-step",
    ),
]

#: Malformed `jobs` containers that must yield no lane at all.
MALFORMED_JOBS_CONTAINERS: typ.Final[list[typ.Any]] = [
    pytest.param({"jobs": "not a mapping"}, id="jobs-is-a-scalar"),
    pytest.param({"jobs": ["build"]}, id="jobs-is-a-list"),
    pytest.param({"jobs": {"build": "not a mapping"}}, id="a-job-is-a-scalar"),
]

#: `timeout-minutes` values that are not a usable ceiling.
UNREADABLE_CEILINGS: typ.Final[list[typ.Any]] = [
    pytest.param(135, 8100.0, id="a-whole-number-of-minutes"),
    pytest.param("135", None, id="minutes-as-a-string"),
    pytest.param(164.5, None, id="a-fraction-of-a-minute"),
    pytest.param(0, None, id="zero-minutes"),
    pytest.param(-135, None, id="negative-minutes"),
    pytest.param("soon", None, id="not-a-number"),
    pytest.param(True, None, id="a-boolean"),
    pytest.param([135], None, id="a-list"),
    pytest.param(None, None, id="absent"),
]

#: `env` values that are not a mapping and so set no watchdog.
MALFORMED_ENVIRONMENTS: typ.Final[list[typ.Any]] = [
    pytest.param("not a mapping", id="a-string"),
    pytest.param(["RUN_RUST_CARGO_WAIT_TIMEOUT=1800"], id="a-list"),
    pytest.param(1800, id="a-number"),
]


def check_a_job_is_read_from_a_synthetic_workflow() -> None:
    """Assert the reading is driven without touching the repository."""
    (job,) = coverage_jobs_of({"ci.yml": workflow()})
    assert job.workflow == "ci.yml", "the entry carries its file name"
    assert job.job == "build-test", "the entry carries its job identifier"
    assert job.steps == 2, "both coverage steps are counted"
    assert job.watchdogs == (1800.0, 1800.0), "the job's watchdog reaches both steps"
    assert job.job_timeout == pytest.approx(8100.0), "minutes convert to seconds"


def check_a_step_declaring_the_watchdog_empty_overrides_its_job() -> None:
    """Assert a blank step declaration overrides the job's watchdog."""
    document = workflow()
    job = document["jobs"]["build-test"]
    job["steps"][0]["env"] = {WATCHDOG_VARIABLE: ""}
    (read,) = coverage_jobs_of({"ci.yml": document})
    assert read.watchdogs == (None, 1800.0), (
        "the step's empty declaration must override its job's value for that "
        "step alone, rather than being skipped in favour of the job's"
    )


def check_a_job_without_a_ceiling_reads_as_none_rather_than_absent() -> None:
    """Assert a missing ceiling survives the reading as None."""
    (job,) = coverage_jobs_of({"ci.yml": workflow(ceiling=None)})
    assert job.job_timeout is None, "a job with no timeout-minutes reads as None"


def check_a_step_without_a_watchdog_reads_as_none_rather_than_absent() -> None:
    """Assert an unset watchdog survives the reading as None."""
    (job,) = coverage_jobs_of({"ci.yml": workflow(watchdog=None)})
    assert job.watchdogs == (None, None), "an unset watchdog reads as None"


def check_a_malformed_or_unrelated_workflow_yields_no_job(
    document: dict[str, object],
) -> None:
    """Assert a shape the reading does not expect yields no coverage job."""
    assert not coverage_jobs_of({"ci.yml": document}), (
        f"{document!r} declares no coverage job"
    )


def check_a_malformed_jobs_container_yields_no_lane(
    document: dict[str, object],
) -> None:
    """Assert a malformed jobs container yields no coverage lane."""
    assert not coverage_jobs_of({"ci.yml": document}), (
        f"{document!r} declares no coverage job"
    )


def check_an_unreadable_ceiling_reads_as_absent(
    ceiling: object, expected: float | None
) -> None:
    """Assert a ceiling that is not a number of minutes reads as absent."""
    (job,) = coverage_jobs_of({"ci.yml": workflow(ceiling=ceiling)})

    if expected is None:
        assert job.job_timeout is None, f"{ceiling!r} is not a usable ceiling"
    else:
        assert job.job_timeout == pytest.approx(expected), f"{ceiling!r} is {expected}s"


def check_a_malformed_environment_reads_as_setting_nothing(
    environment: object,
) -> None:
    """Assert an env that is not a mapping sets no watchdog."""
    document = {
        "jobs": {
            "build-test": {
                "timeout-minutes": 135,
                "env": environment,
                "steps": [{"uses": COVERAGE_STEP}],
            }
        }
    }

    (job,) = coverage_jobs_of({"ci.yml": typ.cast("dict[str, typ.Any]", document)})

    assert job.watchdogs == (None,), (
        f"an env of {environment!r} sets no watchdog, so the lane inherits "
        f"the action's default and must read as unset"
    )


def check_the_acquisition_reads_both_extensions_and_nothing_else(
    tmp_path: pathlib.Path,
) -> None:
    """Assert the acquisition reads both workflow extensions and no prose."""
    lane = (
        "name: controlled\non: push\njobs:\n  coverage:\n"
        "    runs-on: ubuntu-latest\n    timeout-minutes: 30\n"
        "    env:\n"
        f"      {WATCHDOG_VARIABLE}: 600\n"
        "    steps:\n"
        f"      - uses: {COVERAGE_ACTION}@abc123\n"
    )
    for name in ("first.yml", "second.yaml", "notes.txt"):
        (tmp_path / name).write_text(lane, encoding="utf-8")
    assert sorted(workflow_documents(tmp_path)) == ["first.yml", "second.yaml"], (
        "both workflow extensions must be read, and nothing else"
    )
    assert [job.workflow for job in coverage_jobs_in(tmp_path)] == [
        "first.yml",
        "second.yaml",
    ], "a lane in either extension must reach the assertions"