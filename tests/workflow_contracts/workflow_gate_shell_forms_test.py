"""Shell-state regressions for the Windows complexity gate contract.

These cases pin the shell semantics that decide whether a gate command's
failure reaches the job: scoped ``set`` options, option parsing that stops at
``--``, custom shell option polarity, and the effective shell's initial
``errexit`` state. Each case is judged through ``gate_violations`` so the
reader and the rule are exercised together.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import typing as typ

import pytest
from windows_complexity_gate_rules import (
    LINT_TARGET,
    SELF_TEST_TARGET,
    gate_violations,
)

#: A job that enforces the gate, before a case alters one step or setting.
COMPLIANT_STEPS: typ.Final[list[dict[str, object]]] = [
    {"name": "Install Whitaker", "uses": "leynos/shared-actions@abc"},
    {"name": "Provision", "run": "make install-whitaker-windows-target"},
    {"name": "Lint", "run": f"make {LINT_TARGET}"},
    {"name": "Self-test", "run": f"make {SELF_TEST_TARGET}"},
]

#: The compliant job, before a case changes a step or setting.
COMPLIANT_JOB: typ.Final[dict[str, object]] = {
    "runs-on": "ubuntu-latest",
    "steps": COMPLIANT_STEPS,
}


def _with_step(target: str, run: str, **extra: object) -> dict[str, object]:
    """Return the compliant job with the step for *target* replaced.

    Parameters
    ----------
    target : str
        The Make target whose step is changed.
    run : str
        The new ``run`` text.
    **extra : object
        Extra keys, such as ``shell``, for the changed step.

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


@pytest.mark.parametrize("target", [LINT_TARGET, SELF_TEST_TARGET])
@pytest.mark.parametrize(
    ("shell", "masks"),
    [
        (None, False),
        ("bash", False),
        ("bash -e {0}", False),
        ("bash {0}", True),
    ],
    ids=["default", "bash", "custom-errexit", "custom-no-errexit"],
)
def test_effective_errexit_governs_a_later_command(
    target: str, shell: str | None, masks: bool
) -> None:
    """A later command masks the gate only when the shell lacks errexit."""
    extra: dict[str, object] = {} if shell is None else {"shell": shell}
    script = f"make {target}\necho done"
    violations = gate_violations("gate", _with_step(target, script, **extra))
    assert bool(violations) is masks, (
        f"target {target!r} under shell {shell!r} with a later command "
        f"must {'mask' if masks else 'preserve'} the failure: {violations}"
    )


@pytest.mark.parametrize(
    ("script", "masks"),
    [
        (
            f"(set -o pipefail; true)\nmake {LINT_TARGET} | tee out",
            True,
        ),
        (
            f"echo set -o pipefail\nmake {LINT_TARGET} | tee out",
            True,
        ),
        (
            f"set -- -o pipefail\nmake {LINT_TARGET} | tee out",
            True,
        ),
        (
            f"set -euxo pipefail\nmake {LINT_TARGET} | tee out",
            False,
        ),
    ],
    ids=[
        "subshell-set-does-not-escape",
        "echoed-set-is-not-executed",
        "double-dash-stops-options",
        "combined-options-apply",
    ],
)
def test_set_option_forms_control_pipeline_protection(
    script: str, masks: bool
) -> None:
    """Only executable, top-level, well-formed ``set`` options protect a pipe."""
    violations = gate_violations("gate", _with_step(LINT_TARGET, script))
    assert bool(violations) is masks, (
        f"{script!r} must {'mask' if masks else 'preserve'} the pipeline: {violations}"
    )


def test_non_final_and_list_masks_the_self_test() -> None:
    """The self-test uses the same non-final AND-list analysis as the pass."""
    script = f"make {SELF_TEST_TARGET} && echo ok\necho done"
    violations = gate_violations("gate", _with_step(SELF_TEST_TARGET, script))
    assert any(
        SELF_TEST_TARGET in violation and "masks its failure" in violation
        for violation in violations
    ), f"a non-final AND list on the self-test must be reported: {violations}"
