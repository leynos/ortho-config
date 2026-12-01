"""Assertion helpers for the sccache wiring contract.

The collected tests in ``sccache_wiring_test.py`` keep their names, order,
docstrings and parametrisation expressions; the work they do lives here.
Three groups of checks are owned by this module:

- the backend checks, which require every discovered Rust job to select a
  cache backend and report statistics through ``SCCACHE_PATH``;
- the reference checks, which hold every governed shared-actions reference
  to one commit SHA and prove the separately pinned exemption is narrow;
- the guide checks, which sweep the developers' guide's commit-like tokens
  against the pins the workflows actually use.

The guide is read through ``sccache_workflows.GUIDE`` at call time rather
than through a bound import, so the self-tests can substitute prose with
``monkeypatch.setattr(sccache_workflows, "GUIDE", ...)``.

The module names no ``test_*`` functions and holds no doctest examples.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re

import pytest

import sccache_fakes
import sccache_workflows


def check_the_shared_action_references_share_one_sha() -> None:
    """Assert every same-tree reference sits at a single commit."""
    found = sccache_workflows.pinned_shas()
    assert found, "no shared-actions references were found to check"
    assert len(found) == 1, (
        "the shared-actions references are split across more than one SHA: "
        f"{ {sha: sorted(files) for sha, files in found.items()} }"
    )


def check_the_pin_is_not_one_that_exports_no_wrapper() -> None:
    """Assert the pin is not a revision that leaves sccache unwired."""
    text = "\n".join(sccache_workflows.workflow_text().values())
    offending = sorted(
        pin for pin in sccache_workflows.PINS_WITHOUT_THE_WRAPPER if pin in text
    )
    assert not offending, (
        f"these pins install sccache without exporting the rustc wrapper: {offending}"
    )


def check_no_workflow_sets_the_rustc_wrapper_by_name() -> None:
    """Assert the wrapper comes from the action, never from a workflow."""
    setters = sorted(
        name
        for name, text in sccache_workflows.workflow_text().items()
        if re.search(r"^\s*RUSTC_WRAPPER\s*:", text, re.MULTILINE)
    )
    assert not setters, (
        "these workflows set RUSTC_WRAPPER, which overrides the absolute path "
        f"the action exports: {setters}"
    )


def check_the_sweep_finds_the_jobs_that_run_the_rust_setup() -> None:
    """Assert the discovery is not empty and names a job it must find."""
    jobs = sccache_workflows.jobs_running_setup_rust()
    assert jobs, "no job was found running the shared Rust setup"
    assert ("ci.yml", "build-test") in jobs, "the sweep missed the main CI job"


def check_every_rust_job_selects_a_backend(job_key: tuple[str, str]) -> None:
    """Assert each job running the Rust setup selects the cache backend."""
    job = sccache_workflows.jobs_running_setup_rust()[job_key]
    job_name = "/".join(job_key)
    environment = job.get("env") or {}
    if job_key in sccache_workflows.NO_BACKEND_EXPECTED:
        assert "SCCACHE_GHA_ENABLED" not in environment, (
            f"{job_name} is recorded as needing no backend "
            f"({sccache_workflows.NO_BACKEND_EXPECTED[job_key]}) but sets one"
        )
        return
    assert environment.get("SCCACHE_GHA_ENABLED") == "true", (
        f"{job_name} runs the shared Rust setup, so it installs sccache, but "
        "does not set SCCACHE_GHA_ENABLED and would cache into a discarded "
        "local directory"
    )


def check_every_job_with_a_backend_reports_its_statistics(
    job_key: tuple[str, str],
) -> None:
    """Assert each caching job prints sccache's own statistics."""
    job = sccache_workflows.jobs_running_setup_rust()[job_key]
    job_name = "/".join(job_key)
    if job_key in sccache_workflows.NO_BACKEND_EXPECTED:
        pytest.skip(
            f"{job_name} caches nothing: "
            f"{sccache_workflows.NO_BACKEND_EXPECTED[job_key]}"
        )
    steps = job.get("steps") or []
    reporting = [step for step in steps if "--show-stats" in str(step.get("run", ""))]
    assert reporting, (
        f"{job_name} selects an sccache backend but never reports its "
        "statistics, so the wiring cannot be verified from a run"
    )
    commands = "\n".join(str(step.get("run", "")) for step in reporting)
    assert sccache_workflows.STATISTICS_INVOCATION in commands, (
        f"{job_name} must report statistics with "
        f"{sccache_workflows.STATISTICS_INVOCATION!r}; it reports them with "
        f"something else, so it may describe a different binary"
    )
    defaulted = sorted(
        line.strip()
        for line in commands.splitlines()
        if "SCCACHE_PATH" in line
        and sccache_workflows.STATISTICS_INVOCATION not in line
    )
    assert not defaulted, (
        f"{job_name} reaches SCCACHE_PATH through a form that can fall back "
        f"to a bare name: {defaulted}. A default reintroduces the bare name "
        f"at exactly the moment it matters, when the variable is unset, and "
        f"the report then describes whichever binary PATH resolves while "
        f"reading as a healthy one"
    )
    unconditional = [
        str(step.get("name", "<unnamed>"))
        for step in reporting
        if str(step.get("if", "")).strip() != "always()"
    ]
    assert not unconditional, (
        f"{job_name} reports sccache statistics from a step that does not run "
        f"unconditionally, so a failed build reports nothing: {unconditional}"
    )


def check_the_guide_names_no_pin_the_workflows_do_not_use() -> None:
    """Assert the prose's pin claim matches the workflows."""
    in_use = set(sccache_workflows.pinned_shas())
    assert len(in_use) == 1, (
        "this contract reads the single pin in use, which the assertion above "
        f"establishes; found {sorted(in_use)}"
    )
    current = next(iter(in_use))
    # Three kinds of commit the guide may name: the one in use, the one
    # a separately pinned reference sits at, and one this contract
    # exists to keep the tree away from. The exempt revisions are read
    # from the workflows rather than listed, so repinning one of them
    # needs no edit here; without them the guide could not record an
    # exempt pin at all, though the exemption exists precisely so that
    # those references may diverge.
    exempt = sccache_workflows.exempt_shas()
    permitted = {current, *exempt, *sccache_workflows.PINS_WITHOUT_THE_WRAPPER}
    guide = sccache_workflows.GUIDE
    stale = sorted(
        {
            token
            for token in sccache_workflows.GUIDE_SHA.findall(
                guide.read_text(encoding="utf-8")
            )
            if sccache_workflows.is_commit_like(token)
            and not any(pin.startswith(token) for pin in permitted)
        }
    )
    assert not stale, (
        f"{guide.name} names these commits, and none of them is in use: the "
        f"workflows are at {current}, the separately pinned references are at "
        f"{sorted(exempt)}, and "
        f"{sorted(sccache_workflows.PINS_WITHOUT_THE_WRAPPER)} are named "
        f"as the pins to stay away from: {stale}"
    )


def check_an_exempt_reference_must_still_be_pinned_to_a_commit(
    path: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Assert an exempt reference at a mutable ref is still refused."""
    document = sccache_fakes.single_reference_document(path, "main")
    monkeypatch.setattr(
        sccache_workflows,
        "workflow_text",
        sccache_fakes.reader_for(document),
    )
    with pytest.raises(AssertionError, match=r"not pinned"):
        sccache_workflows.pinned_shas()


def check_an_exempt_reference_at_its_own_commit_is_still_allowed(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Assert an exempt reference may sit at a commit of its own."""
    other = "1" * 40
    exempt_path = next(iter(sccache_workflows.PINNED_SEPARATELY))
    document = sccache_fakes.setup_and_exempt_document("0" * 40, other, exempt_path)
    monkeypatch.setattr(
        sccache_workflows,
        "workflow_text",
        sccache_fakes.reader_for(document),
    )
    assert sorted(sccache_workflows.pinned_shas()) == ["0" * 40], (
        "the exempt reference's own commit must stay out of the one-SHA set"
    )


def check_two_workflows_may_name_the_same_job(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Assert both documents' same-named jobs survive the sweep."""
    monkeypatch.setattr(
        sccache_workflows,
        "workflow_text",
        sccache_fakes.two_documents_sharing_a_job_name,
    )
    found = sccache_workflows.jobs_running_setup_rust()
    assert sorted(found) == [
        ("first.yml", "build-test"),
        ("second.yml", "build-test"),
    ], "both jobs must survive the sweep; a name-keyed reading keeps one"
    # Both keys, not one. A reader that kept the tuple keys and assigned
    # whichever job it saw last to both of them satisfies the assertion
    # above perfectly, and is the same loss wearing the right shape.
    for workflow, expected in (("first.yml", "a"), ("second.yml", "b")):
        step = found[workflow, "build-test"]["steps"][0]["uses"]
        assert step.endswith(expected * 40), (
            f"{workflow} must carry its own document's job, not the other's; "
            f"it carries {step!r}"
        )


def check_the_guide_may_record_a_separately_pinned_revision(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Assert the guide may name the commit an exempt reference sits at."""
    common = "0" * 40
    other = "1" * 40
    exempt_path = next(iter(sccache_workflows.PINNED_SEPARATELY))
    document = sccache_fakes.setup_and_exempt_document(common, other, exempt_path)
    monkeypatch.setattr(
        sccache_workflows,
        "workflow_text",
        sccache_fakes.reader_for(document),
    )
    monkeypatch.setattr(
        sccache_workflows,
        "GUIDE",
        sccache_fakes.guide_naming(
            f"The tree is at {common}; {exempt_path} is at {other}."
        ),
    )
    check_the_guide_names_no_pin_the_workflows_do_not_use()


def check_the_guide_still_cannot_name_a_pin_nothing_uses(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Assert the guide's allowance is narrow as well as sufficient."""
    common = "0" * 40
    other = "1" * 40
    stale = "2" * 40
    exempt_path = next(iter(sccache_workflows.PINNED_SEPARATELY))
    document = sccache_fakes.setup_and_exempt_document(common, other, exempt_path)
    monkeypatch.setattr(
        sccache_workflows,
        "workflow_text",
        sccache_fakes.reader_for(document),
    )
    monkeypatch.setattr(
        sccache_workflows,
        "GUIDE",
        sccache_fakes.guide_naming(f"The tree is at {stale}."),
    )
    with pytest.raises(AssertionError, match="none of them is in use"):
        check_the_guide_names_no_pin_the_workflows_do_not_use()
