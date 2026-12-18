"""Execution evidence for the Windows complexity gate contract.

A step can mention the gate without running it: a dry-run alias, a quoted
echo, an unresolved condition, or a pipeline whose shell lacks `pipefail`. The
rules test covers the wording of a job; these cases pin the shell policy and
condition evaluation that decide whether the target really executes.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import typing as typ

import pytest
from windows_complexity_gate import _first_running
from windows_complexity_gate_rules import (
    LINT_TARGET,
    SELF_TEST_TARGET,
    enforces_the_gate,
    gate_violations,
)
from workflow_gate_conditions import is_execution_evidence

#: A job that enforces the gate, before a case alters one step or setting.
COMPLIANT_STEPS: typ.Final[list[dict[str, object]]] = [
    {"name": "Install Whitaker", "uses": "leynos/shared-actions@abc"},
    {"name": "Provision", "run": "make install-whitaker-windows-target"},
    {"name": "Lint", "run": f"make {LINT_TARGET}"},
    {"name": "Self-test", "run": f"make {SELF_TEST_TARGET}"},
]

#: A job that enforces the gate, before a case alters one step or setting.
COMPLIANT_JOB: typ.Final[dict[str, object]] = {
    "runs-on": "ubuntu-latest",
    "steps": COMPLIANT_STEPS,
}


def _with_step(
    target: str, run: str, **extra: object
) -> dict[str, object]:
    """Return the compliant job with the step for *target* replaced.

    Parameters
    ----------
    target : str
        The Make target whose step is changed.
    run : str
        The new ``run`` text.
    **extra : object
        Extra keys, such as ``shell`` or ``if``, for the changed step.

    Returns
    -------
    dict
        The altered job.
    """
    steps = [
        {**step, "run": run, **extra}
        if step.get("run") == f"make {target}"
        else step
        for step in COMPLIANT_STEPS
    ]
    return {**COMPLIANT_JOB, "steps": steps}


@pytest.mark.parametrize(
    ("shell", "masks"),
    [
        (None, True),
        ("bash", False),
        ("bash -e {0}", True),
        ("bash -e +o pipefail {0}", True),
        ("bash --noprofile --norc -eo pipefail {0}", False),
        ("bash -euo pipefail {0}", False),
    ],
    ids=[
        "default",
        "bash",
        "custom-no-pipefail",
        "custom-disabled-pipefail",
        "explicit-pipefail",
        "combined",
    ],
)
def test_a_pipeline_depends_on_the_effective_shell(shell: str | None, masks: bool) -> None:
    """A pipeline masks unless the effective shell enables `pipefail`.

    GitHub's unspecified Linux shell is `bash -e {0}`, which has no
    `pipefail`; only explicit `shell: bash` or a custom command naming
    `pipefail` protects the recipe's status.
    """
    extra: dict[str, object] = {} if shell is None else {"shell": shell}
    job = _with_step(LINT_TARGET, f"make {LINT_TARGET} | tee out", **extra)
    violations = gate_violations("gate", job)
    assert bool(violations) is masks, (
        f"shell {shell!r} with a pipeline must {'mask' if masks else 'preserve'} "
        f"the status: {violations}"
    )


@pytest.mark.parametrize("shell", ["bash", "bash -e {0}", None])
def test_a_pipeline_guarded_by_the_script_is_accepted(shell: str | None) -> None:
    """An explicit `set -o pipefail` overrides the shell's default policy."""
    extra: dict[str, object] = {} if shell is None else {"shell": shell}
    script = f"set -o pipefail\nmake {LINT_TARGET} | tee out"
    job = _with_step(LINT_TARGET, script, **extra)
    assert gate_violations("gate", job) == [], (
        f"{script!r} under shell {shell!r} must preserve the status"
    )


@pytest.mark.parametrize("shell", ["bash", "bash -e {0}", None])
def test_set_plus_pipefail_masks_a_pipeline(shell: str | None) -> None:
    """Turning `pipefail` off in the script masks a pipeline under any shell."""
    extra: dict[str, object] = {} if shell is None else {"shell": shell}
    script = f"set +o pipefail\nmake {LINT_TARGET} | tee out"
    job = _with_step(LINT_TARGET, script, **extra)
    assert gate_violations("gate", job), (
        f"{script!r} under shell {shell!r} must be reported"
    )


def test_restoring_pipefail_after_disabling_it_is_accepted() -> None:
    """The last `set` state wins, including under `shell: bash`."""
    script = (
        f"set +o pipefail\nset -o pipefail\n"
        f"make {LINT_TARGET} | tee out"
    )
    job = _with_step(LINT_TARGET, script, shell="bash")
    assert gate_violations("gate", job) == [], (
        "a later `set -o pipefail` must restore pipeline protection"
    )


def test_job_defaults_supply_the_effective_shell() -> None:
    """A job `defaults.run.shell` applies to steps that name no shell."""
    job = {
        **_with_step(LINT_TARGET, f"make {LINT_TARGET} | tee out"),
        "defaults": {"run": {"shell": "bash"}},
    }
    assert gate_violations("gate", job) == [], (
        "a job default of `shell: bash` protects the pipeline"
    )


def test_a_mask_after_a_chain_is_rejected() -> None:
    """A later `|| true` catches a failure of an earlier AND-OR chain."""
    job = _with_step(LINT_TARGET, f"make {LINT_TARGET} && echo ok || true")
    assert any("masks its failure" in v for v in gate_violations("gate", job)), (
        "a fallback after the gate chain must be reported"
    )


def test_a_fallback_on_an_later_subshell_does_not_mask() -> None:
    """A `|| true` inside a later parenthesised group does not catch the gate."""
    job = _with_step(LINT_TARGET, f"make {LINT_TARGET} && (echo ok || true)")
    assert gate_violations("gate", job) == [], (
        "a fallback inside a later subshell must not be reported"
    )


def test_a_masked_self_test_is_rejected() -> None:
    """A self-test that swallows its own failure cannot prove the gate fails."""
    job = _with_step(SELF_TEST_TARGET, f"make {SELF_TEST_TARGET} || true")
    violations = gate_violations("gate", job)
    assert any(
        SELF_TEST_TARGET in violation and "masks its failure" in violation
        for violation in violations
    ), f"a masked self-test must be reported: {violations}"


@pytest.mark.parametrize(
    "script",
    [
        f"make --just-print {LINT_TARGET}",
        f"make --recon {LINT_TARGET}",
        f"make --dry-run {LINT_TARGET}",
        f"make -n {LINT_TARGET}",
        f"make -kn {LINT_TARGET}",
        f"make --question {LINT_TARGET}",
        f"make --touch {LINT_TARGET}",
    ],
    ids=["just-print", "recon", "dry-run", "short-n", "short-kn", "question", "touch"],
)
def test_a_non_executing_make_option_is_not_the_gate(script: str) -> None:
    """A Make option that prints, queries, or touches runs no recipe."""
    steps: list[dict[str, object]] = [{"run": script}]
    assert _first_running(steps, LINT_TARGET, {}) is None, (
        f"{script!r} must not count as executing the gate"
    )
    assert not enforces_the_gate("gate", _with_step(LINT_TARGET, script)), (
        f"{script!r} must not make the job a gate"
    )


def test_a_dry_run_assignment_value_still_counts_as_execution() -> None:
    """A value beginning with a flag is an assignment, not a dry-run option."""
    script = f"make {LINT_TARGET} RUSTFLAGS=-Dwarnings"
    steps: list[dict[str, object]] = [{"run": script}]
    assert _first_running(steps, LINT_TARGET, {}) == 0, (
        f"{script!r} must count as executing the gate"
    )
    assert enforces_the_gate("gate", _with_step(LINT_TARGET, script)), (
        f"{script!r} must enforce the gate"
    )


def test_a_command_split_over_a_continuation_counts_as_execution() -> None:
    """A backslash continuation joins the target onto the Make command."""
    script = f"make \\\n    {LINT_TARGET}"
    steps: list[dict[str, object]] = [{"run": script}]
    assert _first_running(steps, LINT_TARGET, {}) == 0, (
        f"{script!r} must count as executing the gate"
    )
    assert enforces_the_gate("gate", _with_step(LINT_TARGET, script)), (
        f"{script!r} must enforce the gate"
    )


def test_a_non_final_and_list_masks_the_gate() -> None:
    """Bash ignores errexit for a non-final AND-list command."""
    script = f"make {LINT_TARGET} && echo ok\necho done"
    job = _with_step(LINT_TARGET, script)
    assert any("masks its failure" in v for v in gate_violations("gate", job)), (
        f"a non-final AND list followed by another command must be reported: {script!r}"
    )


def test_a_terminal_and_list_keeps_the_gate_failure() -> None:
    """A terminal AND list's failed status remains the step's final status."""
    script = f"make {LINT_TARGET} && echo ok"
    job = _with_step(LINT_TARGET, script)
    assert gate_violations("gate", job) == [], (
        f"a terminal AND list must preserve the gate failure: {script!r}"
    )


def test_printed_make_text_does_not_attach_a_fallback() -> None:
    """A fallback on text printed by echo does not mask the real gate."""
    script = f"echo make {LINT_TARGET} || true\nmake {LINT_TARGET}"
    job = _with_step(LINT_TARGET, script)
    assert gate_violations("gate", job) == [], (
        f"only the executable gate may carry a fallback: {script!r}"
    )


def test_make_print_database_executes_the_recipe() -> None:
    """`make -p` prints the database and then executes the recipe as usual."""
    steps = [{"run": f"make -p {LINT_TARGET}"}]
    assert _first_running(steps, LINT_TARGET, {}) == 0, (
        "`make -p` executes recipes and must count as the gate"
    )
    assert enforces_the_gate("gate", _with_step(LINT_TARGET, f"make -p {LINT_TARGET}")), (
        "`make -p` must count as an enforcing gate"
    )


@pytest.mark.parametrize(
    "script",
    [
        f"echo 'make {LINT_TARGET}'",
        f'echo "make {LINT_TARGET}"',
        f"echo make {LINT_TARGET}",
        f"# make {LINT_TARGET}",
    ],
    ids=["single-quoted", "double-quoted", "printed-argument", "comment"],
)
def test_text_that_merely_names_make_is_not_execution(script: str) -> None:
    """A target named in quoted text, an argument, or a comment runs nothing."""
    steps: list[dict[str, object]] = [{"run": script}]
    assert _first_running(steps, LINT_TARGET, {}) is None, (
        f"{script!r} must not count as executing the gate"
    )
    assert not enforces_the_gate("gate", _with_step(LINT_TARGET, script)), (
        f"{script!r} must not make the job a gate"
    )


@pytest.mark.parametrize(
    ("condition", "expected"),
    [
        ("${{ 1 == 0 }}", False),
        ("${{ 1 == 1 }}", True),
        ("${{ 'Hello' != 'hello' }}", False),
        ("${{ 'Hello' == 'hello' }}", True),
        ("${{ 1 != true }}", False),
        ("${{ 1 == true }}", True),
        ("${{ '1' == 1 }}", True),
        ("${{ 'abc' == 0 }}", False),
        ("${{ null == 0 }}", True),
        ("${{ '1e0' != 1 }}", False),
        ("${{ always() }}", False),
    ],
    ids=[
        "false-comparison",
        "true-comparison",
        "case-insensitive-not-equal",
        "case-insensitive-equal",
        "number-not-boolean",
        "number-boolean",
        "string-number",
        "non-numeric-string",
        "null-zero",
        "exponent-string",
        "unsupported-call",
    ],
)
def test_constant_conditions_follow_github_equality(
    condition: str, expected: bool
) -> None:
    """Constant conditions use GitHub's case-insensitive loose equality."""
    assert is_execution_evidence({"if": condition}) is expected, (
        f"{condition!r} must be evaluated as {expected}"
    )


def test_an_unresolved_step_condition_is_not_execution() -> None:
    """A skipped lint step does not make the job a gate."""
    job = _with_step(LINT_TARGET, f"make {LINT_TARGET}", **{"if": "${{ 1 == 0 }}"})
    assert gate_violations("gate", job) == [], (
        "a job whose pass never runs has nothing to enforce"
    )
    assert not enforces_the_gate("gate", job), (
        "an unresolved step condition must not count as execution evidence"
    )


@pytest.mark.parametrize(
    "script",
    [
        f"make other-{LINT_TARGET}",
        f"make GATE={LINT_TARGET}",
        f"make {LINT_TARGET}.extra",
        f"make {LINT_TARGET}=1",
        f"make {LINT_TARGET}'.extra'",
    ],
    ids=[
        "longer-target",
        "variable-assignment",
        "dotted-suffix",
        "assigned-suffix",
        "joined-quoted-suffix",
    ],
)
def test_a_target_that_is_not_the_make_argument_is_not_execution(script: str) -> None:
    """A longer target or a variable value does not name the gate recipe."""
    steps: list[dict[str, object]] = [{"run": script}]
    assert _first_running(steps, LINT_TARGET, {}) is None, (
        f"{script!r} must not count as executing the gate"
    )
    assert not enforces_the_gate("gate", _with_step(LINT_TARGET, script)), (
        f"{script!r} must not make the job a gate"
    )
