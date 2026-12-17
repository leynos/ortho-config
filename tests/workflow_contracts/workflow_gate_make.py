"""Which workflow step actually executes a Make target.

A workflow's ``run`` text is shell, not a call graph: a target can appear in
an echo, a comment, a dry run, or a different recipe whose name merely starts
with the target. This module extracts the Make invocation that is actually
executed, so the gate contracts count only real runs.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ

from workflow_gate_conditions import step_execution_evidence
from workflow_gate_shell_forms import unquoted


def _make_invocation(target: str) -> str:
    """Return a pattern matching an executed Make command for *target*.

    The command may carry options or leading variable assignments. Flags that
    only print or query are excluded because none of them runs the recipe:
    `-n`, `--dry-run`, `--just-print` and `--recon` print it, `-q` and
    `--question` only ask, and `-t`/`--touch` touch targets. `-p` alone is not
    excluded: it prints the database and still executes the recipe.

    Parameters
    ----------
    target : str
        The Make target that must run.

    Returns
    -------
    str
        A pattern for `re.compile`.

    Examples
    --------
    >>> bool(re.search(_make_invocation("lint"), "make lint"))
    True
    >>> bool(re.search(_make_invocation("lint"), "make -n lint"))
    False
    >>> bool(re.search(_make_invocation("lint"), "make --dry-run lint"))
    False
    >>> bool(re.search(_make_invocation("lint"), "make --just-print lint"))
    False
    >>> bool(re.search(_make_invocation("lint"), "make --recon lint"))
    False
    >>> bool(re.search(_make_invocation("lint"), "make -p lint"))
    True
    >>> bool(re.search(_make_invocation("lint"), "make -j8 lint"))
    True
    >>> bool(re.search(_make_invocation("lint"), "echo make lint"))
    False
    >>> bool(re.search(_make_invocation("lint"), "make other-lint"))
    False
    >>> bool(re.search(_make_invocation("lint"), "make GATE=lint"))
    False
    >>> bool(re.search(_make_invocation("lint"), "make lint.extra"))
    False
    >>> bool(re.search(_make_invocation("lint"), "make lint=1"))
    False
    """
    dry_run = (
        r"(?![^\n;&|]*?(?<![\w-])"
        r"(?:-\w*n\w*|--dry-run|--just-print|--recon|-q|--question|-t|--touch)"
        r"(?![\w-]))"
    )
    assignment = r"(?:[A-Za-z_][A-Za-z0-9_]*=(?:\S*|'[^']*'|\"[^\"]*\")\s+)*"
    return (
        rf"(?:^|[\n;&|])\s*{assignment}make\b{dry_run}"
        rf"[^\n;&|]*?\s{re.escape(target)}(?=$|[\s;&|)<>])"
    )


def _first_running(
    steps: typ.Sequence[dict[str, object]], target: str, cell: dict[str, str]
) -> int | None:
    """Return the index of the first step running *target* on one leg.

    Parameters
    ----------
    steps : sequence of dict
        The job's steps, in declaration order, which is the order GitHub runs
        them in.
    target : str
        The Make target the step must invoke.
    cell : dict
        The matrix values of the leg being judged.

    Returns
    -------
    int or None
        The step's index, or ``None`` when no step runs that target there.

    Examples
    --------
    >>> steps = [{"run": "make check"}, {"run": "make lint"}]
    >>> _first_running(steps, "lint", {})
    1
    >>> _first_running(steps, "install-whitaker-windows-target", {}) is None
    True
    >>> guarded = [{"run": "make lint", "if": "${{ matrix.platform == 'windows' }}"}]
    >>> _first_running(guarded, "lint", {"platform": "linux"}) is None
    True

    The target must appear as a whole word, so a longer target that merely
    starts with its name is not accepted. `make lint-whitaker-windows-extra`
    is a different recipe, and reading it as the gate would pass a job whose
    actual gate never ran. A dry run is not execution either: `make -n`
    prints the recipes, so it cannot prove the lint ran.

    >>> _first_running([{"run": "make lint-whitaker-windows-extra"}], "lint-whitaker-windows", {}) is None
    True
    >>> _first_running([{"run": "make -n lint-whitaker-windows"}], "lint-whitaker-windows", {}) is None
    True
    >>> _first_running([{"run": "make --just-print lint-whitaker-windows"}], "lint-whitaker-windows", {}) is None
    True
    >>> _first_running([{"run": "echo 'make lint-whitaker-windows'"}], "lint-whitaker-windows", {}) is None
    True
    >>> _first_running([{"run": "make lint-whitaker-windows", "if": "${{ 1 == 0 }}"}], "lint-whitaker-windows", {}) is None
    True
    >>> _first_running([{"run": "BUILD_STANDARD=0 make lint-whitaker-windows"}], "lint-whitaker-windows", {})
    0
    >>> _first_running([{"run": "make -p lint-whitaker-windows"}], "lint-whitaker-windows", {})
    0
    """
    pattern = re.compile(_make_invocation(target))
    for index, step in enumerate(steps):
        script = unquoted(str(step.get("run", "")))
        if pattern.search(script) and step_execution_evidence(step, cell):
            return index
    return None
