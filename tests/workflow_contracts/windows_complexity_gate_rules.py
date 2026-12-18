"""The rules the Windows complexity gate contract enforces.

`windows_complexity_gate` answers questions about workflow text: can this step
run, which runners can this leg land on, does this job swallow failures. This
module asks the one question the contract cares about — does this job actually
enforce the gate — and answers it as a list of violations.

The rules live here, apart from the readers, so that the real workflow in
`ci.yml` and a synthetic job written in a test are judged by the same code.
A rule that stopped rejecting anything would pass a compliant workflow either
way; the synthetic violations in `windows_complexity_gate_rules_test.py` are
what make a broken rule visible.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import typing as typ

from windows_complexity_gate import (
    _first_running,
    _is_failure_tolerant,
    _leg_is_linux,
    _runs,
    _step_dicts,
)
from workflow_gate_conditions import is_execution_evidence
from workflow_gate_shell_forms import masks_failure
from workflow_gate_shell_state import shell_policy
from workflow_legs import legs


#: The Make targets that make up the gate. They live here, with the rules that
#: name them, so a synthetic job and the real workflow are judged by the same
#: strings.
LINT_TARGET: typ.Final[str] = "lint-whitaker-windows"
PREREQUISITE_TARGET: typ.Final[str] = "check-whitaker-windows-target"
INSTALL_TARGET: typ.Final[str] = "install-whitaker-windows-target"
SELF_TEST_TARGET: typ.Final[str] = "check-windows-complexity-gate"
#: The name of the step that installs the suite itself. It is a `uses` step,
#: so `_first_running` cannot find it: that searches `run` text.
INSTALL_STEP: typ.Final[str] = "Install Whitaker"


def gate_violations(job_id: str, job: dict[str, object]) -> list[str]:
    """Return every way *job* fails to enforce the Windows complexity gate.

    The rules are the contract's, in one place, so that a job read from
    `ci.yml` and a job written in a test are judged identically. A violation
    is one thing that would let the gate stop gating: a leg that runs the pass
    without provisioning the target, without the self-test, or in a way a
    failure cannot block a merge.

    Parameters
    ----------
    job_id : str
        The job's key, used to name it in a violation.
    job : dict
        A parsed workflow job.

    Returns
    -------
    list of str
        One sentence per violation, empty for a job that enforces the gate.

    Examples
    --------
    >>> compliant = {
    ...     "runs-on": "ubuntu-latest",
    ...     "steps": [
    ...         {"name": "Install Whitaker", "uses": "example/action@abc"},
    ...         {"run": "make install-whitaker-windows-target"},
    ...         {"run": "make lint-whitaker-windows"},
    ...         {"run": "make check-windows-complexity-gate"},
    ...     ],
    ... }
    >>> gate_violations("gate", compliant)
    []
    >>> tolerant = dict(compliant, **{"continue-on-error": True})
    >>> gate_violations("gate", tolerant)[0]
    'gate marks the job continue-on-error, so its pass cannot block a merge'
    """
    steps = _step_dicts(job)
    found: list[str] = []
    for leg in legs("workflows", job_id, job):
        gate = _first_running(steps, LINT_TARGET, leg.cell)
        if gate is None:
            continue
        if _is_failure_tolerant(job):
            found.append(
                f"{job_id} marks the job continue-on-error, so its pass "
                "cannot block a merge"
            )
        if _is_failure_tolerant(steps[gate]):
            found.append(f"{job_id} marks `make {LINT_TARGET}` continue-on-error")
        policy = shell_policy(steps[gate], job)
        if not _propagates_failure(
            str(steps[gate].get("run", "")),
            LINT_TARGET,
            errexit=policy.errexit,
            pipefail=policy.pipefail,
        ):
            found.append(
                f"{job_id} runs `make {LINT_TARGET}` in a form that masks its "
                "failure, so the gate cannot block a merge"
            )
        found.extend(_provisioning_violations(job_id, job, steps, leg.cell))
        if not _leg_is_linux(leg):
            found.append(f"{job_id} runs the pass on a leg that can land off Linux")
    return found


def _propagates_failure(
    script: str,
    target: str,
    *,
    errexit: bool = True,
    pipefail: bool = False,
) -> bool:
    """Report whether a step's script lets *target*'s failure reach the job.

    Parameters
    ----------
    script : str
        The step's ``run`` text.
    target : str
        The Make target whose status must propagate.
    errexit : bool
        Whether the effective shell starts with ``errexit`` enabled.
    pipefail : bool
        Whether the effective shell starts with ``pipefail`` enabled.

    Returns
    -------
    bool
        Whether a failure of the target fails the step.

    Examples
    --------
    >>> _propagates_failure("make lint", "lint")
    True
    >>> _propagates_failure("make lint || true", "lint")
    False
    >>> _propagates_failure("make lint || :", "lint")
    False
    >>> _propagates_failure("set +e\\nmake lint", "lint")
    False
    >>> _propagates_failure("make lint | tee out", "lint")
    False
    >>> _propagates_failure("make lint | tee out", "lint", pipefail=True)
    True
    >>> _propagates_failure("set +o pipefail\\nmake lint | tee out", "lint", pipefail=True)
    False
    >>> _propagates_failure("make lint || echo failed", "lint")
    False
    """
    return not masks_failure(
        script,
        target,
        errexit_default=errexit,
        pipefail_default=pipefail,
    )


def _install_step(
    steps: typ.Sequence[dict[str, object]], cell: dict[str, str]
) -> int | None:
    """Return the index of the step that installs the suite, if it runs here.

    Parameters
    ----------
    steps : sequence of dict
        The job's steps in declaration order.
    cell : dict
        The matrix values of the leg being judged.

    Returns
    -------
    int or None
        The install step's index, or ``None`` when it does not run here.
    """
    for index, step in enumerate(steps):
        if step.get("name") == INSTALL_STEP and _runs(step, cell):
            return index
    return None


def _provisioning_violations(
    job_id: str,
    job: dict[str, object],
    steps: typ.Sequence[dict[str, object]],
    cell: dict[str, str],
) -> list[str]:
    """Return the provisioning and self-test violations for one leg.

    Parameters
    ----------
    job_id : str
        The job's key, used to name it in a violation.
    job : dict
        The parsed job, for its effective shell defaults.
    steps : sequence of dict
        The job's steps in declaration order.
    cell : dict
        The matrix values of the leg being judged.

    Returns
    -------
    list of str
        One sentence per violation.
    """
    return [
        *_install_violations(job_id, steps, cell),
        *_self_test_violations(job_id, job, steps, cell),
    ]


def _install_violations(
    job_id: str,
    steps: typ.Sequence[dict[str, object]],
    cell: dict[str, str],
) -> list[str]:
    """Return violations for the suite install and target provisioning steps.

    Parameters
    ----------
    job_id : str
        The job's key, used to name it in a violation.
    steps : sequence of dict
        The job's steps in declaration order.
    cell : dict
        The matrix values of the leg being judged.

    Returns
    -------
    list of str
        One sentence per missing or late provisioning step.
    """
    where = cell or "its only leg"
    gate = _first_running(steps, LINT_TARGET, cell)
    found: list[str] = []
    installer = _install_step(steps, cell)
    if installer is None:
        found.append(
            f"{job_id} runs the pass on {where} without installing Whitaker"
        )
    elif installer > gate:
        found.append(
            f"{job_id} installs Whitaker after the pass on {where}; "
            "a later step cannot provision an earlier one"
        )
    install = _first_running(steps, INSTALL_TARGET, cell)
    if install is None:
        found.append(
            f"{job_id} runs the pass on {where} without `make {INSTALL_TARGET}`"
        )
    elif install > gate:
        found.append(
            f"{job_id} provisions the target after the pass on {where}; "
            "a later step cannot provision an earlier one"
        )
    return found


def _self_test_violations(
    job_id: str,
    job: dict[str, object],
    steps: typ.Sequence[dict[str, object]],
    cell: dict[str, str],
) -> list[str]:
    """Return violations for the step proving the gate can still fail.

    Parameters
    ----------
    job_id : str
        The job's key, used to name it in a violation.
    job : dict
        The parsed job, for its effective shell defaults.
    steps : sequence of dict
        The job's steps in declaration order.
    cell : dict
        The matrix values of the leg being judged.

    Returns
    -------
    list of str
        One sentence per missing, tolerant, or masked self-test.
    """
    where = cell or "its only leg"
    self_test = _first_running(steps, SELF_TEST_TARGET, cell)
    if self_test is None:
        return [f"{job_id} runs the pass on {where} without `make {SELF_TEST_TARGET}`"]
    step = steps[self_test]
    if _is_failure_tolerant(step):
        return [f"{job_id} marks `make {SELF_TEST_TARGET}` continue-on-error"]
    policy = shell_policy(step, job)
    if not _propagates_failure(
        str(step.get("run", "")),
        SELF_TEST_TARGET,
        errexit=policy.errexit,
        pipefail=policy.pipefail,
    ):
        return [
            f"{job_id} runs `make {SELF_TEST_TARGET}` in a form that masks its "
            "failure, so the gate cannot block a merge"
        ]
    return []


def enforces_the_gate(job_id: str, job: dict[str, object]) -> bool:
    """Report whether *job* runs the pass on a leg where the step can run.

    A step that is disabled, or guarded to a leg this job never reaches, gives
    the job the appearance of a gate without one. Counting it would let a
    contract pass over a workflow whose only complexity check never runs, so
    the caller asks this rather than searching the job's step text.

    Parameters
    ----------
    job_id : str
        The job's key, used only to name its legs.
    job : dict
        A parsed workflow job.

    Returns
    -------
    bool
        Whether at least one leg runs the pass.

    Examples
    --------
    >>> job = {"runs-on": "ubuntu-latest", "steps": [{"run": "make lint-whitaker-windows"}]}
    >>> enforces_the_gate("gate", job)
    True
    >>> disabled = {"runs-on": "ubuntu-latest",
    ...             "steps": [{"run": "make lint-whitaker-windows", "if": False}]}
    >>> enforces_the_gate("gate", disabled)
    False
    >>> guarded = {
    ...     "runs-on": "${{ matrix.runner }}",
    ...     "strategy": {"matrix": {"include": [{"platform": "linux", "runner": "ubuntu-latest"}]}},
    ...     "steps": [{"run": "make lint-whitaker-windows",
    ...                "if": "${{ matrix.platform == 'windows' }}"}],
    ... }
    >>> enforces_the_gate("gate", guarded)
    False

    A job condition GitHub can evaluate before starting must not skip the job.
    `${{ 1 == 2 }}` is not one of the constant spellings `is_disabled` knows,
    but GitHub skips the job, and a skipped job reports success while running
    nothing.

    >>> skipped = {"runs-on": "ubuntu-latest", "if": "${{ 1 == 2 }}",
    ...            "steps": [{"run": "make lint-whitaker-windows"}]}
    >>> enforces_the_gate("gate", skipped)
    False
    """
    if not is_execution_evidence(job):
        return False
    steps = _step_dicts(job)
    return any(
        _first_running(steps, LINT_TARGET, leg.cell) is not None
        for leg in legs("workflows", job_id, job)
    )

