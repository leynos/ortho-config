"""Contract tests for the sccache wiring across the Rust workflows.

sccache needs two halves to do anything: a rustc wrapper, so the
compiler is actually invoked through it, and a backend, so the cache has
somewhere to live. Either half alone is worse than neither, because the
job pays the install and reports nothing amiss.

This repository ran with neither for a long time. The shared Rust setup
action installs sccache whenever ``use-sccache`` is true, which is its
default, and at pin ``32c8ea64`` it exported neither ``RUSTC_WRAPPER``
nor ``SCCACHE_GHA_ENABLED``. Every Rust job here installed sccache and
compiled uncached.

The wrapper half is deliberately not set here. A bare
``RUSTC_WRAPPER: sccache`` resolves through ``PATH``, and an invocation
that resolves nothing compiles uncached without entering the hit-rate
denominator, so the failure is invisible in the statistic a reader would
check; whitaker #409 measured 69 such invocations. The action exports
the absolute path of the sccache it installed, and stands aside when a
caller has already set the variable, so a value here would replace that
path with a bare name.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import pytest

import sccache_workflows
from sccache_checks import (
    check_an_exempt_reference_at_its_own_commit_is_still_allowed,
    check_an_exempt_reference_must_still_be_pinned_to_a_commit,
    check_every_job_with_a_backend_reports_its_statistics,
    check_every_rust_job_selects_a_backend,
    check_no_workflow_sets_the_rustc_wrapper_by_name,
    check_the_guide_may_record_a_separately_pinned_revision,
    check_the_guide_names_no_pin_the_workflows_do_not_use,
    check_the_guide_still_cannot_name_a_pin_nothing_uses,
    check_the_pin_is_not_one_that_exports_no_wrapper,
    check_the_shared_action_references_share_one_sha,
    check_the_sweep_finds_the_jobs_that_run_the_rust_setup,
    check_two_workflows_may_name_the_same_job,
)


def test_the_shared_action_references_share_one_sha() -> None:
    """Assert every same-tree reference sits at a single commit.

    A partial repin is the failure: the guide and the pull request body
    both claim one SHA, and a single reference left behind makes that
    claim false while looking like housekeeping in a diff.
    """
    check_the_shared_action_references_share_one_sha()


def test_the_pin_is_not_one_that_exports_no_wrapper() -> None:
    """Assert the pin is not a revision that leaves sccache unwired.

    `32c8ea64` installs sccache and exports neither the wrapper nor a
    backend. Returning to it would restore a state in which every Rust
    job pays the install and compiles uncached, which no other assertion
    here would notice.
    """
    check_the_pin_is_not_one_that_exports_no_wrapper()


def test_no_workflow_sets_the_rustc_wrapper_by_name() -> None:
    """Assert the wrapper comes from the action, never from a workflow.

    A bare name resolves through `PATH`, and an invocation that resolves
    nothing compiles uncached without entering the hit-rate denominator.
    The action stands aside when the caller has set the variable, so a
    value here silently wins.
    """
    check_no_workflow_sets_the_rustc_wrapper_by_name()


def test_the_sweep_finds_the_jobs_that_run_the_rust_setup() -> None:
    """Assert the discovery is not empty and names a job it must find.

    The two assertions below are both satisfied by a sweep that returns
    nothing, so the sweep itself is pinned.
    """
    check_the_sweep_finds_the_jobs_that_run_the_rust_setup()


@pytest.mark.parametrize(
    "job_key", sorted(sccache_workflows.jobs_running_setup_rust())
)
def test_every_rust_job_selects_a_backend(job_key: tuple[str, str]) -> None:
    """Assert each job running the Rust setup selects the cache backend.

    Without a backend sccache falls back to a local directory the runner
    discards, so the wrapper the action exports caches into nothing. The
    exclusions are named individually with the reason they compile
    nothing, rather than being a blanket allowance.
    """
    check_every_rust_job_selects_a_backend(job_key)


@pytest.mark.parametrize(
    "job_key", sorted(sccache_workflows.jobs_running_setup_rust())
)
def test_every_job_with_a_backend_reports_its_statistics(
    job_key: tuple[str, str],
) -> None:
    """Assert each caching job prints sccache's own statistics.

    The wiring is invisible from the outside: a job with no wrapper and a
    job with one both succeed, and only the compile-request and hit
    counts tell them apart. Without this step there is no way to prove
    the cache is being used, or to notice later that it stopped.

    The command is asserted, not the step name, and it must invoke the
    binary through `SCCACHE_PATH` with no default. A bare
    `sccache --show-stats` reports on whichever binary `PATH` resolves,
    which is the same defect the wrapper half of this contract exists to
    prevent, and `${SCCACHE_PATH:-sccache}` is that bare name wearing
    the variable's clothes: it reintroduces the fallback at exactly the
    moment it matters, when the setup action has not exported the
    variable. Checking for the substring alone accepted it.

    The step's condition is asserted too. A step with no condition, or
    one guarded on success, reports nothing when the build fails, and a
    failed build is exactly the run whose compile-request and hit counts
    explain it. Reading only the joined commands cannot see that: the
    text is identical either way.
    """
    check_every_job_with_a_backend_reports_its_statistics(job_key)


def test_the_guide_names_no_pin_the_workflows_do_not_use() -> None:
    """Assert the prose's pin claim matches the workflows.

    This contract exists because the claim was wrong. The guide said the
    two exempt references stayed "at their own pin, `6b5cdc2d`", and no
    reference in the tree was at that SHA: every one of them sat at the
    same pin as the rest. A reader repinning the tree, or judging
    whether a partial repin had happened, would have been reading a
    number from nowhere.

    Nothing else catches it. The one-SHA assertion reads the workflows
    and says nothing about the prose, and prose is exactly where a stale
    pin survives a repin, because the repin touches the workflows only.

    The sweep is over commit-looking tokens rather than over a sentence,
    so it does not break when the paragraph is reworded. Two answers are
    allowed: a prefix of the SHA in use, and a pin named in
    `PINS_WITHOUT_THE_WRAPPER`, which the guide cites precisely because
    the tree must not be at it, and the commit a separately pinned
    reference sits at, because the exemption in `PINNED_SEPARATELY` is
    an allowance for those references to diverge and the guide is
    entitled to say where they have.

    Run identifiers are excluded by `is_commit_like`, which is where
    that judgement and its cost are written down.
    """
    check_the_guide_names_no_pin_the_workflows_do_not_use()


@pytest.mark.parametrize("path", sorted(sccache_workflows.PINNED_SEPARATELY))
def test_an_exempt_reference_must_still_be_pinned_to_a_commit(
    path: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The exemption is from the single-SHA rule and from nothing else.

    `rust-build-release` and `mutation-cargo` may sit at a commit of
    their own. They may not sit at a branch. Skipping them before the
    pinning assertion let `rust-build-release@main` past every check
    here, and that is the reference least suited to a mutable ref, since
    it builds what gets published.

    The reader is driven with a controlled document rather than the
    patterns being checked in isolation. My first version of this test
    asserted only that `SHA` rejects `@main`, which is a property of
    the pattern and not of the reader: it never called `pinned_shas`,
    so restoring the unsafe ordering left it passing. A fixture that
    survives the mutation it exists to catch discriminates nothing.

    Every exempt path is driven, so an exemption added later cannot
    bypass the pinning rule without somebody noticing.
    """
    check_an_exempt_reference_must_still_be_pinned_to_a_commit(path, monkeypatch)


def test_an_exempt_reference_at_its_own_commit_is_still_allowed(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Assert the refusal above is narrow as well as sufficient.

    The exemption has to keep working: these two references may sit at a
    commit of their own without the one-SHA assertion reporting a
    partial repin. A reader that refused every exempt reference would
    pass the test above and break the thing the exemption exists for.
    """
    check_an_exempt_reference_at_its_own_commit_is_still_allowed(monkeypatch)


def test_two_workflows_may_name_the_same_job(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A job identifier is unique only inside its own document.

    The discovery is keyed by workflow and job for this reason. Keyed by
    name alone, a `build-test` added to a second workflow would replace
    the first, and the parametrised assertions would report on one job
    while appearing to cover both. Nothing about the result would say
    so, which is why this is asserted rather than left to the current
    tree, where the identifiers happen to differ.

    `jobs_running_setup_rust` is driven with its input replaced rather
    than reimplemented here. An earlier version of this test built its
    own correctly keyed mapping and asserted that; it therefore held a
    property of the loop it had just written, and left the reader free
    to regress to name-only keys without failing. The substitution is
    made at `workflow_text`, the single reader the parsed view is
    derived from, so the YAML parse is exercised on the way through.
    """
    check_two_workflows_may_name_the_same_job(monkeypatch)


@pytest.mark.parametrize(
    ("token", "swept", "why"),
    [
        pytest.param("34119577952", False, "an eleven-digit run identifier", id="run-id"),
        pytest.param("31908409573", False, "an eleven-digit run identifier", id="run-id-2"),
        pytest.param("12345678", True, "an all-decimal eight-character pin", id="decimal-pin"),
        pytest.param("1" * 40, True, "an all-decimal whole commit", id="decimal-sha"),
        pytest.param("0e3c4d24", True, "an ordinary abbreviation", id="abbreviation"),
        pytest.param("0e3c4d24e43aa48b511d94f3b902711eb02138df", True, "a whole commit", id="whole"),
    ],
)
def test_the_run_identifier_exclusion_is_narrow(
    token: str, swept: bool, why: str
) -> None:
    """Assert the exclusion drops run identifiers and nothing else.

    The sweep above went red on the guide's five run identifiers, which
    are eleven digits and so inside the pattern's range and made of
    characters it accepts. Excluding them is easy to do too widely: a
    "contains a hex letter" test reads naturally and silently stops
    sweeping an eight-character abbreviation that happens to be all
    decimal, which is about one commit in forty-three and is exactly the
    class this contract exists to catch.

    So the discrimination is by length, and both directions are pinned
    here rather than left to the guide's current text, which contains no
    all-decimal abbreviation to fail on.
    """
    assert sccache_workflows.is_commit_like(token) is swept, (
        f"{token!r} is {why}, so the sweep must "
        f"{'include' if swept else 'skip'} it"
    )


def test_the_guide_may_record_a_separately_pinned_revision(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """The exemption is an allowance to diverge; the guide may say where.

    `PINNED_SEPARATELY` exists so two references can sit at a commit of
    their own, and the guide's whole job is to record what the tree
    does. A sweep permitting only the common pin reports a correctly
    documented exempt revision as stale, which pushes the next reader
    into deleting an accurate sentence to make a contract pass.

    Driven with the tree and the guide both replaced, because this
    repository's exempt references happen to sit at the common pin
    today, so the real files cannot tell the two readings apart.
    """
    check_the_guide_may_record_a_separately_pinned_revision(monkeypatch)


def test_the_guide_still_cannot_name_a_pin_nothing_uses(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Assert the allowance above is narrow as well as sufficient.

    A sweep widened until it permitted anything would satisfy the case
    above and stop catching the defect this contract was written for: a
    repin that moved the workflows and left the prose behind.
    """
    check_the_guide_still_cannot_name_a_pin_nothing_uses(monkeypatch)