"""Violating workflows the gate contract must reject.

`windows_complexity_gate_test.py` reads the repository's real `ci.yml`, so it
can only show that the file in front of it passes. That is half a contract: a
rule that stopped rejecting anything would still pass against a compliant
workflow. These tests supply the other half, with small job dictionaries that
break one rule each, and require `gate_violations` to name the break.

The jobs here are deliberately minimal. They are not valid GitHub workflows
and are not read by anything but the rules, so they carry only what a rule
looks at: `runs-on`, the steps, and the conditions under which a step runs.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import typing as typ

import pytest
from windows_complexity_gate_rules import (
    INSTALL_TARGET,
    LINT_TARGET,
    SELF_TEST_TARGET,
    enforces_the_gate,
    gate_violations,
)

#: A job that enforces the gate, which each case below breaks in one way.
COMPLIANT_JOB: typ.Final[dict[str, object]] = {
    "runs-on": "ubuntu-latest",
    "steps": [
        {"name": "Install Whitaker", "uses": "leynos/shared-actions@abc"},
        {"name": "Provision", "run": f"make {INSTALL_TARGET}"},
        {"name": "Lint", "run": f"make {LINT_TARGET}"},
        {"name": "Self-test", "run": f"make {SELF_TEST_TARGET}"},
    ],
}


def job_with(**changes: object) -> dict[str, object]:
    """Return the compliant job with *changes* applied at job scope.

    Parameters
    ----------
    **changes : object
        Job keys to replace or add.

    Returns
    -------
    dict
        The altered job.
    """
    return {**COMPLIANT_JOB, **changes}


def job_with_steps(steps: typ.Sequence[dict[str, object]]) -> dict[str, object]:
    """Return the compliant job with its steps replaced.

    Parameters
    ----------
    steps : sequence of dict
        The steps the job should run.

    Returns
    -------
    dict
        The altered job.
    """
    return {**COMPLIANT_JOB, "steps": list(steps)}


def test_the_compliant_job_is_accepted() -> None:
    """The baseline has no violation, so every case below isolates one.

    Without this, a rule that rejected everything would satisfy every
    rejection test that follows.
    """
    assert gate_violations("gate", COMPLIANT_JOB) == [], (
        "the compliant job must have no violations"
    )


def test_a_failure_tolerant_job_is_rejected() -> None:
    """`continue-on-error` on the job lets a red gate pass the workflow.

    This is the failure the whole contract exists to prevent: a check that
    runs but cannot block a merge.
    """
    violations = gate_violations("gate", job_with(**{"continue-on-error": True}))
    assert any("continue-on-error" in violation for violation in violations), (
        f"a tolerant job must be reported: {violations}"
    )


def test_a_failure_tolerant_gate_step_is_rejected() -> None:
    """`continue-on-error` on the lint step is the same escape, one level down."""
    steps = [
        {**step, "continue-on-error": True}
        if step.get("run") == f"make {LINT_TARGET}"
        else step
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
    ]
    violations = gate_violations("gate", job_with_steps(steps))
    assert any(LINT_TARGET in violation for violation in violations), (
        f"a tolerant lint step must be reported: {violations}"
    )


@pytest.mark.parametrize(
    ("target", "why"),
    [
        (INSTALL_TARGET, "a leg that lints without the target's standard library"),
        (SELF_TEST_TARGET, "a gate with nothing proving it can still fail"),
    ],
    ids=["missing-install", "missing-self-test"],
)
def test_a_missing_prerequisite_is_rejected(target: str, why: str) -> None:
    """Both provisioning steps are required on the leg that runs the pass.

    *why* names the failure each absence causes, so a renamed target cannot
    make the two cases look alike while testing one thing.
    """
    steps = [
        step
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
        if step.get("run") != f"make {target}"
    ]
    violations = gate_violations("gate", job_with_steps(steps))
    assert any(target in violation for violation in violations), (
        f"{why} must be reported: {violations}"
    )


def test_an_install_after_the_pass_is_rejected() -> None:
    """A later step cannot provision an earlier one, so order is part of the rule."""
    steps = [
        {"name": "Install Whitaker", "uses": "leynos/shared-actions@abc"},
        {"name": "Lint", "run": f"make {LINT_TARGET}"},
        {"name": "Provision", "run": f"make {INSTALL_TARGET}"},
        {"name": "Self-test", "run": f"make {SELF_TEST_TARGET}"},
    ]
    violations = gate_violations("gate", job_with_steps(steps))
    assert any("after the pass" in violation for violation in violations), (
        f"a late install must be reported: {violations}"
    )


def test_a_missing_self_test_is_rejected() -> None:
    """The gate is only evidence while something proves it can still fail."""
    steps = [
        step
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
        if step.get("run") != f"make {SELF_TEST_TARGET}"
    ]
    violations = gate_violations("gate", job_with_steps(steps))
    assert any(SELF_TEST_TARGET in violation for violation in violations), (
        f"a missing self-test must be reported: {violations}"
    )


#: A matrix naming a Windows runner, so a matrix arm resolves to one.
WINDOWS_MATRIX: typ.Final[dict[str, object]] = {
    "matrix": {"include": [{"runner": "windows-latest"}]},
}


@pytest.mark.parametrize(
    ("runs_on", "strategy"),
    [
        ("windows-latest", None),
        ("${{ matrix.runner }}", WINDOWS_MATRIX),
        ("${{ matrix.runner || 'windows-latest' }}", WINDOWS_MATRIX),
        ("${{ inputs.runner || 'ubuntu-latest' }}", None),
        ("${{ github.event.pull_request.title || 'ubuntu-latest' }}", None),
        (
            "${{ matrix.runner }}",
            {"matrix": "${{ fromJSON(needs.plan.outputs.matrix) }}"},
        ),
        (
            "${{ matrix.runner || 'ubuntu-latest' }}",
            {"matrix": "${{ fromJSON(needs.plan.outputs.matrix) }}"},
        ),
    ],
    ids=[
        "plain-label",
        "matrix-arm",
        "fallback-literal",
        "open-ended-runner",
        "github-selectable-runner",
        "unresolved-string-matrix",
        "unresolved-matrix-with-linux-fallback",
    ],
)
def test_a_leg_that_can_land_off_linux_is_rejected(
    runs_on: str, strategy: dict[str, object] | None
) -> None:
    """The pass needs the suite Linux installs, so the leg must be Linux-only.

    The second case is a matrix arm naming a Windows runner and the third a
    fallback that can select one. Both can land off Linux, and the rule has to
    see that rather than accepting a label it happens to resolve first. The
    fourth names an identifier the reader cannot enumerate at all: it can
    select any runner, so the Ubuntu literal it falls back to is not proof
    that the leg lands there.
    """
    job = job_with(**{"runs-on": runs_on})
    if strategy is not None:
        job = {**job, "strategy": strategy}
    violations = gate_violations("gate", job)
    assert any("Linux" in violation for violation in violations), (
        f"a leg that can land off Linux must be reported: {violations}"
    )


def test_a_step_disabled_by_condition_is_not_counted() -> None:
    """A lint step that can never run does not make the job a gate.

    With the pass disabled, the job enforces nothing, so `gate_violations`
    reports no violation for it and the caller must not count it as a gate.
    The real-file test counts only jobs that run the pass.
    """
    steps = [
        {**step, "if": False}
        if step.get("run") == f"make {LINT_TARGET}"
        else step
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
    ]
    assert gate_violations("gate", job_with_steps(steps)) == [], (
        "a job that never lints has nothing to enforce"
    )


def test_a_disabled_pass_is_not_a_gate() -> None:
    """A job whose only pass cannot run does not count as a gate.

    Counting it would let the workflow satisfy a contract whose whole point is
    that some job runs the pass. This is the assertion the real-file test
    relies on when it requires at least one enforcing job.
    """
    steps = [
        {**step, "if": False}
        if step.get("run") == f"make {LINT_TARGET}"
        else step
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
    ]
    assert not enforces_the_gate("gate", job_with_steps(steps)), (
        "a job that never runs the pass must not count as a gate"
    )


def test_a_pass_guarded_to_another_leg_is_not_a_gate() -> None:
    """A step the matrix excludes on every leg of its job never runs.

    The comparison is evaluated against the leg's own cell, so a Windows guard
    on a Linux-only matrix leaves no leg running the pass.
    """
    job = {
        "runs-on": "${{ matrix.runner }}",
        "strategy": {"matrix": {"include": [{"platform": "linux", "runner": "ubuntu-latest"}]}},
        "steps": [
            {
                "run": f"make {LINT_TARGET}",
                "if": "${{ matrix.platform == 'windows' }}",
            }
        ],
    }
    assert not enforces_the_gate("gate", job), (
        "a pass guarded to another platform must not count as a gate"
    )


def test_a_longer_target_name_is_not_the_gate() -> None:
    """A recipe whose name merely starts with the pass does not count.

    Reading it as the pass would let a job satisfy the contract while the
    gate itself never ran. The matcher requires the target as a whole word.
    """
    steps = [
        {**step, "run": f"make {LINT_TARGET}-extra"}
        if step.get("run") == f"make {LINT_TARGET}"
        else step
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
    ]
    assert not enforces_the_gate("gate", job_with_steps(steps)), (
        "a longer target name must not count as the pass"
    )


def test_the_gate_named_among_other_arguments_is_found() -> None:
    """A real invocation the word boundary must not reject.

    `VAR=1 make <target>` runs the recipe, so the boundary is applied to the
    target rather than to the whole command. A dry run is the opposite case:
    `make -n <target>` prints the recipe and runs nothing, so it is not a
    gate and must be rejected.
    """
    running = f"BUILD_STANDARD=0 make {LINT_TARGET}"
    steps = [
        {**step, "run": running}
        if step.get("run") == f"make {LINT_TARGET}"
        else step
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
    ]
    assert enforces_the_gate("gate", job_with_steps(steps)), (
        f"{running!r} runs the pass and must count as a gate"
    )
    dry_run = f"make -n {LINT_TARGET}"
    steps = [
        {**step, "run": dry_run}
        if step.get("run") == f"make {LINT_TARGET}"
        else step
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
    ]
    assert not enforces_the_gate("gate", job_with_steps(steps)), (
        f"{dry_run!r} executes nothing and must not count as a gate"
    )


@pytest.mark.parametrize(
    "script",
    [
        f"make {LINT_TARGET} || true",
        f"make {LINT_TARGET} || :",
        f"make {LINT_TARGET} || echo failed",
        f"make {LINT_TARGET} || exit 0",
        f"set +e\nmake {LINT_TARGET}",
        f"set +e\nmake {LINT_TARGET}\nset -e",
        f"set +o pipefail\nmake {LINT_TARGET} | tee out",
        f"set -o pipefail\nset +o pipefail\nmake {LINT_TARGET} | tee out",
        f"make {LINT_TARGET} | tee out",
        f"make {LINT_TARGET} | tee out\n",
        f"make {LINT_TARGET} && echo ok || true",
        f"echo 'C:\\\\'\nmake {LINT_TARGET} || true",
    ],
    ids=[
        "or-true",
        "or-colon",
        "or-echo",
        "or-exit-zero",
        "set-plus-e",
        "set-plus-e-the-gate",
        "pipefail-off",
        "pipefail-restored-then-off",
        "bare-pipe-default-shell",
        "bare-pipe-trailing-newline",
        "fallback-after-chain",
        "backslash-in-single-quotes",
    ],
)
def test_a_failure_masking_invocation_is_rejected(script: str) -> None:
    """The step must let the recipe's failure reach the job.

    Any `||` fallback attached to the make command runs a command whose status
    becomes the command's, so `|| true`, `|| :`, `|| echo` and `|| exit 0` all
    report success. `set +e` in effect at the command makes its status
    ignorable, even with a later `set -e`. A pipeline masks when `pipefail` is
    off, which includes GitHub's default Linux shell `bash -e {0}` and a
    script that turns `pipefail` back off after enabling it.
    """
    steps = [
        {**step, "run": script}
        if step.get("run") == f"make {LINT_TARGET}"
        else step
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
    ]
    assert gate_violations("gate", job_with_steps(steps)), (
        f"a masked pass must be reported: {script!r}"
    )


@pytest.mark.parametrize(
    "script",
    [
        f"set -o pipefail\nmake {LINT_TARGET} | tee out",
        f"set -euxo pipefail\nmake {LINT_TARGET} | tee out",
        f"set +o pipefail\nset -o pipefail\nmake {LINT_TARGET} | tee out",
        f"echo 'never || true'\nmake {LINT_TARGET}",
        f"echo ok || true\nmake {LINT_TARGET}",
        f"echo ok || true && make {LINT_TARGET}",
        f"make {LINT_TARGET} && (echo ok || true)",
        f'make {LINT_TARGET}  # not || true',
    ],
    ids=[
        "pipefail",
        "combined-pipefail",
        "pipefail-restored",
        "quoted-text",
        "fallback-on-another-command",
        "fallback-earlier-command-same-line",
        "fallback-in-later-subshell",
        "comment",
    ],
)
def test_a_status_preserving_step_is_a_gate(script: str) -> None:
    """Explicit `pipefail` and scoping keep the recipe's status.

    Enabling `pipefail` in the script protects a pipeline, and restoring it
    after turning it off wins. A `|| true` on another command does not attach
    to the make command, so it cannot mask the gate's status, and a `|| true`
    inside a quoted string or a comment never runs. None of these masks.
    """
    steps = [
        {**step, "run": script}
        if step.get("run") == f"make {LINT_TARGET}"
        else step
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
    ]
    assert gate_violations("gate", job_with_steps(steps)) == [], (
        f"a status-preserving step must not be reported: {script!r}"
    )


def test_a_job_skipped_by_a_constant_comparison_is_not_a_gate() -> None:
    """GitHub skips the job, and a skipped job reports success.

    `${{ 1 == 2 }}` is not one of the constant spellings `is_disabled` knows,
    so counting "not known to be disabled" as execution evidence would let a
    job that never runs satisfy the contract.
    """
    job = job_with(**{"if": "${{ 1 == 2 }}"})
    assert not enforces_the_gate("gate", job), (
        "a job GitHub skips must not count as a gate"
    )


def test_a_job_with_a_true_constant_comparison_is_a_gate() -> None:
    """A constant comparison the reader can evaluate as true is evidence."""
    job = job_with(**{"if": "${{ 1 == 1 }}"})
    assert enforces_the_gate("gate", job), (
        "a job whose condition is provably true must count as a gate"
    )


def test_a_missing_whitaker_install_is_rejected() -> None:
    """The suite itself must be installed on the leg that lints.

    Provisioning the target's standard library is not enough: without the
    suite there is no lint to run.
    """
    steps = [
        step
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
        if step.get("name") != "Install Whitaker"
    ]
    violations = gate_violations("gate", job_with_steps(steps))
    assert any("without installing Whitaker" in v for v in violations), (
        f"a missing suite install must be reported: {violations}"
    )


def test_a_whitaker_install_after_the_pass_is_rejected() -> None:
    """An install placed after the lint cannot provision it."""
    steps = [
        {**step}
        for step in COMPLIANT_JOB["steps"]  # type: ignore[union-attr]
        if step.get("name") != "Install Whitaker"
    ]
    install = {"name": "Install Whitaker", "uses": "leynos/shared-actions@abc"}
    steps.append(install)
    violations = gate_violations("gate", job_with_steps(steps))
    assert any("installs Whitaker after the pass" in v for v in violations), (
        f"a late suite install must be reported: {violations}"
    )
