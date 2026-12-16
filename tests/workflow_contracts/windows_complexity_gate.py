"""Readers that decide what a workflow step or job actually does.

The contract in :mod:`windows_complexity_gate_test` asks whether the gate
runs, on which leg, after its prerequisites, and in a way a failure can
block a merge. Each of those questions is really about GitHub's own
semantics — a constant condition, a matrix guard, a runner expression, a
`continue-on-error` — and each is easy to answer wrongly in a way that
makes the contract pass over a gate nobody runs.

The readers live here, with their own examples, so the contract reads as
assertions about the gate rather than as parsing. They are also why the
contract stays inside the 400-line limit `AGENTS.md` sets.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ

from workflow_legs import is_linux, runs_on_linux, step_runs_on

#: A ``matrix.<key>`` reference inside a ``runs-on`` expression.
MATRIX_REFERENCE: typ.Final[re.Pattern[str]] = re.compile(r"matrix\.([A-Za-z_][\w-]*)")

#: A context this reader cannot resolve to runner labels. A `runs-on` that
#: names one can select any runner, so no literal it falls back to proves
#: where the leg lands. `github.*` and `matrix.*` are excluded because the
#: first is event data the job cannot change the runner with, and the second
#: is what `MATRIX_REFERENCE` enumerates.
UNRESOLVED_IDENTIFIER: typ.Final[re.Pattern[str]] = re.compile(
    r"\b(?:inputs|needs|env|runner|steps|vars|secrets)\."
)

#: A quoted string a comparison introduces, which names no runner.
COMPARISON_OPERAND: typ.Final[re.Pattern[str]] = re.compile(r"(?:==|!=)\s*'([^']+)'")

#: A quoted string anywhere in a ``runs-on`` expression.
QUOTED_LITERAL: typ.Final[re.Pattern[str]] = re.compile(r"'([^']+)'")


#: The conditions GitHub evaluates to a constant false, as written. A YAML
#: ``if:`` is an expression, so ``0``, ``false``, ``null`` and the empty string
#: all skip the work; the braced and bare spellings are both accepted for the
#: ones that can appear either way.
DISABLED_CONDITIONS: typ.Final[frozenset[str]] = frozenset(
    {
        "false",
        "0",
        "null",
        '""',
        "''",
        "${{ false }}",
        "${{ 0 }}",
        "${{ null }}",
    }
)


def is_disabled(entry: dict[str, object]) -> bool:
    """Report whether a step or job can never run.

    A step or job carrying ``if: false`` is accepted by ``workflow_reading``
    like any other, so one could satisfy every assertion below while running
    no gate at all. An absent condition is not a disabled one: that is the
    ordinary case, and it stays enabled.

    Parameters
    ----------
    entry : dict
        A parsed workflow step or job.

    Returns
    -------
    bool
        Whether it is unconditionally skipped.

    Examples
    --------
    >>> is_disabled({"run": "make lint"})
    False
    >>> is_disabled({"run": "make lint", "if": False})
    True
    >>> is_disabled({"run": "make lint", "if": 0})
    True
    >>> is_disabled({"run": "make lint", "if": "${{ false }}"})
    True
    >>> is_disabled({"run": "make lint", "if": "${{ null }}"})
    True
    >>> is_disabled({"run": "make lint", "if": "${{ matrix.platform == 'linux' }}"})
    False
    """
    condition = entry.get("if")
    if condition is None:
        return False
    if isinstance(condition, bool):
        return not condition
    return str(condition).strip().lower() in DISABLED_CONDITIONS


def _run_steps(job: dict[str, object]) -> list[str]:
    """Return the `run:` bodies of one job's enabled steps.

    Parameters
    ----------
    job : dict
        A parsed workflow job.

    Returns
    -------
    list of str
        Every shell body the job runs, in declaration order.
    """
    return [
        str(step["run"])
        for step in (job.get("steps") or [])
        if isinstance(step, dict) and "run" in step and not is_disabled(step)
    ]


def _step_dicts(job: dict[str, object]) -> list[dict[str, object]]:
    """Return one job's steps that are mappings.

    Parameters
    ----------
    job : dict
        A parsed workflow job.

    Returns
    -------
    list of dict
        The steps, in declaration order.
    """
    return [step for step in (job.get("steps") or []) if isinstance(step, dict)]


def _runs(
    step: dict[str, object], cell: dict[str, str]
) -> bool:
    """Report whether *step* runs on the leg with matrix *cell*.

    `is_disabled` recognises only constant conditions. A condition that tests
    the matrix, such as `matrix.platform == 'windows'`, excludes the step from
    some legs and keeps it on others, and which is which depends on the job's
    matrix. Evaluating it per leg is what stops a gate job from counting an
    install that only a leg the pass never reaches would run.

    Parameters
    ----------
    step : dict
        The step to evaluate.
    cell : dict
        The matrix values of one leg.

    Returns
    -------
    bool
        Whether the step runs on that leg.

    Examples
    --------
    >>> _runs({"run": "make lint"}, {"platform": "linux"})
    True
    >>> _runs({"run": "make lint", "if": False}, {"platform": "linux"})
    False
    >>> _runs({"run": "make lint", "if": "${{ matrix.platform == 'windows' }}"}, {"platform": "linux"})
    False
    >>> _runs({"run": "make lint", "if": "${{ matrix.platform == 'windows' }}"}, {"platform": "windows"})
    True
    """
    return not is_disabled(step) and step_runs_on(step, cell)


def _runner_alternatives(label: str) -> list[str]:
    """Return the quoted runner labels an expression can select.

    A quoted string in a `runs-on` expression is either an alternative runner
    or a comparison operand. `matrix.runner || 'windows-latest'` names a
    runner; `github.event_name == 'pull_request'` names an event. Only the
    second is exempt, so a literal is skipped exactly when a comparison
    operator introduces *that occurrence*.

    Occurrences matter, not values. `inputs.runner == 'windows-latest' &&
    'windows-latest' || 'ubuntu-latest'` compares against Windows and can then
    select it; dropping every occurrence of the compared value would leave
    only the Ubuntu alternative and call a job Linux-only that can land on
    Windows.

    Parameters
    ----------
    label : str
        One `runs-on` entry, possibly an expression.

    Returns
    -------
    list of str
        The quoted labels that are runner alternatives, in source order.

    Examples
    --------
    >>> _runner_alternatives("${{ matrix.runner || 'windows-latest' }}")
    ['windows-latest']
    >>> _runner_alternatives("${{ github.event_name == 'pull_request' && matrix.runner }}")
    []
    >>> _runner_alternatives("ubuntu-latest")
    []
    >>> _runner_alternatives("${{ inputs.runner == 'windows-latest' && 'windows-latest' || 'ubuntu-latest' }}")
    ['windows-latest', 'ubuntu-latest']
    """
    return [
        match.group(1)
        for match in QUOTED_LITERAL.finditer(label)
        if not _is_compared_operand(label, match.start())
    ]


def _is_compared_operand(label: str, start: int) -> bool:
    """Report whether the literal at *start* is a comparison operand.

    A literal is an operand when `==` or `!=` immediately precedes it, as in
    `event == 'pull_request'`, or immediately follows it, as in
    `'ubuntu-latest' == inputs.runner`. Both directions are operands: an
    expression may put the constant on the left, and a literal read as a
    runner because the operator was on its right would let a job land on a
    label the expression never selects as a runner.

    Parameters
    ----------
    label : str
        The whole `runs-on` entry.
    start : int
        Where the literal's opening quote begins.

    Returns
    -------
    bool
        Whether `==` or `!=` introduces, or immediately follows, this
        occurrence.

    Examples
    --------
    >>> label = "x == 'a' && 'b'"
    >>> [_is_compared_operand(label, m.start()) for m in QUOTED_LITERAL.finditer(label)]
    [True, False]
    >>> left = "'ubuntu-latest' == inputs.runner"
    >>> [_is_compared_operand(left, m.start()) for m in QUOTED_LITERAL.finditer(left)]
    [True]
    """
    prefix = label[:start].rstrip()
    if prefix.endswith(("==", "!=")):
        return True
    match = QUOTED_LITERAL.match(label, start)
    if match is None:
        return False
    return label[match.end() :].lstrip().startswith(("==", "!="))


def _leg_is_linux(leg: object) -> bool:
    """Report whether every runner a leg's `runs-on` can choose is Linux.

    `workflow_legs.runs_on_linux` answers whether *any* alternative is Linux,
    which is right for asking whether a job may run there and wrong for
    asking whether it can only run there. A `runs-on` expression chooses
    between its matrix arms and any quoted alternative it names, so all of
    them are checked; a `runs-on` with no expression is a single label and is
    checked as one.

    Parameters
    ----------
    leg : workflow_legs.Leg
        The leg to judge.

    Returns
    -------
    bool
        Whether the leg can only land on Linux.

    Examples
    --------
    >>> from workflow_legs import Leg
    >>> single = {"runs-on": "${{ matrix.runner }}"}
    >>> _leg_is_linux(Leg("ci.yml", "gate", {"runner": "ubuntu-latest"}, single))
    True
    >>> _leg_is_linux(Leg("ci.yml", "gate", {"runner": "windows-latest"}, single))
    False
    >>> fallback = {"runs-on": "${{ matrix.runner || 'windows-latest' }}"}
    >>> _leg_is_linux(Leg("ci.yml", "gate", {"runner": "ubuntu-latest"}, fallback))
    False

    An expression naming an identifier this reader cannot enumerate can select
    any runner, and the literal it falls back to is not proof of where the leg
    lands: `inputs.runner || 'ubuntu-latest'` chooses the input whenever it is
    set. Such an expression is not Linux-only, whatever literals it names.

    >>> open_ended = {"runs-on": "${{ inputs.runner || 'ubuntu-latest' }}"}
    >>> _leg_is_linux(Leg("ci.yml", "gate", {"runner": "ubuntu-latest"}, open_ended))
    False
    """
    runs_on = str(leg.job.get("runs-on", ""))
    if "${{" in runs_on:
        if UNRESOLVED_IDENTIFIER.search(runs_on):
            return False
        keys = MATRIX_REFERENCE.findall(runs_on)
        alternatives = _runner_alternatives(runs_on)
        if not keys and not alternatives:
            return False
        matrix_arms = [
            leg.cell[key] for key in keys if key in leg.cell and _selects_runner(runs_on, key)
        ]
        return all(is_linux(label) for label in [*matrix_arms, *alternatives])
    return runs_on_linux(leg)


def _selects_runner(runs_on: str, key: str) -> bool:
    """Report whether matrix *key*'s value is a runner the expression selects.

    A matrix key used only as a comparison operand is not a runner: in
    `matrix.platform == 'linux' && matrix.runner`, `platform` decides which
    runner string is chosen, and its value (`linux`) is a label no runner
    answers to. Counting it would read a Linux-only job as selecting `linux`,
    a label `is_linux` may not recognise, and is simply not a runner at all.
    A key the expression selects, or names in a non-comparison position such
    as `|| matrix.runner`, stays a runner.

    Parameters
    ----------
    runs_on : str
        The whole `runs-on` expression.
    key : str
        One matrix key the expression names.

    Returns
    -------
    bool
        Whether the key is selected as a runner rather than only compared.

    Examples
    --------
    >>> _selects_runner("${{ matrix.runner }}", "runner")
    True
    >>> _selects_runner("${{ matrix.runner || 'ubuntu-latest' }}", "runner")
    True
    >>> _selects_runner(
    ...     "${{ matrix.platform == 'linux' && matrix.runner }}", "platform"
    ... )
    False
    >>> _selects_runner(
    ...     "${{ matrix.platform == 'linux' && matrix.runner }}", "runner"
    ... )
    True

    The operand may sit on either side: `'windows' == matrix.platform` compares
    the same key, so its value is still not a runner.

    >>> _selects_runner(
    ...     "${{ 'windows' == matrix.platform && 'ubuntu-latest' }}", "platform"
    ... )
    False
    >>> _selects_runner("${{ matrix.platform != 'linux' && matrix.runner }}", "platform")
    False
    """
    for match in MATRIX_REFERENCE.finditer(runs_on):
        if match.group(1) != key:
            continue
        before = runs_on[: match.start()].rstrip()
        after = runs_on[match.end() :].lstrip()
        if before.endswith(("==", "!=")) or after.startswith(("==", "!=")):
            continue
        return True
    return False


def _make_invocation(target: str) -> str:
    """Return a pattern matching a Make command that runs *target*.

    The target may follow options or variable assignments, which is why the
    command is matched as a whole rather than as `make <target>`. `_` is a
    word character, so `\\b` alone would let `lint-whitaker-windows-extra`
    match the shorter name; the lookarounds require a real separator on both
    sides. The flags that only print or query are excluded, because none of
    them runs the recipe: `-n` and `--dry-run` print it, `-q` only asks, and
    `-p`/`--print-data-base` dump the database.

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
    >>> bool(re.search(_make_invocation("lint"), "make -j8 lint"))
    True
    """
    dry_run = r"(?![^\n;&|]*?(?<![\w-])(?:-\w*n|--dry-run|-q|--question|-p|--print-data-base)(?![\w-]))"
    return (
        rf"(?<![\w-])make\b{dry_run}[^\n;&|]*?{re.escape(target)}(?![\w-])"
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
    >>> _first_running([{"run": "BUILD_STANDARD=0 make lint-whitaker-windows"}], "lint-whitaker-windows", {})
    0
    """
    pattern = re.compile(_make_invocation(target))
    for index, step in enumerate(steps):
        if pattern.search(str(step.get("run", ""))) and _runs(step, cell):
            return index
    return None


def _is_failure_tolerant(entry: dict[str, object]) -> bool:
    """Report whether a job or step lets a failure pass.

    `continue-on-error` may be a boolean or an expression; any value that is
    not a definite false is treated as tolerance, because the safe reading
    for a contract that demands an enforcing gate is that an unreadable
    setting might excuse the failure.

    Parameters
    ----------
    entry : dict
        A parsed workflow job or step.

    Returns
    -------
    bool
        Whether the entry can swallow a failure.

    Examples
    --------
    >>> _is_failure_tolerant({"run": "make lint"})
    False
    >>> _is_failure_tolerant({"run": "make lint", "continue-on-error": True})
    True
    >>> _is_failure_tolerant({"run": "make lint", "continue-on-error": False})
    False
    >>> _is_failure_tolerant({"continue-on-error": "${{ matrix.advisory }}"})
    True
    """
    setting = entry.get("continue-on-error")
    if setting is None:
        return False
    return setting is not False
