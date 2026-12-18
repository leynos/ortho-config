"""Shell forms that decide whether a Make target's failure reaches the job.

`masks_failure` asks one question of a step's ``run`` text: can the make
command that runs the gate still fail the step? The forms below answer no, and
each hides a failure of *that command*:

- a ``||`` fallback attached to the make command, because the fallback runs and
  its status becomes the command's, so `make lint || echo failed` reports
  success;
- ``set +e`` in effect at the make command, because a failing status is then
  ignored;
- a pipeline from the make command while ``pipefail`` is off, because the pipe
  reports the last stage's status;
- a non-final AND list such as `make lint && echo ok` followed by another
  command, because Bash ignores ``errexit`` for a command inside an AND list
  and the later command can make the step succeed.

GitHub runs an unspecified Linux shell as ``bash -e {0}`` without
``pipefail``, while an explicit ``shell: bash`` enables it. A custom shell is
parsed for its option polarity and initial ``errexit``. The caller passes that
effective policy, and top-level ``set`` invocations in the script override it
in order, so a later restore is honoured. Subshell option changes do not
affect the parent.

The check is scoped to the make command's own AND-OR list: a ``|| true`` on an
earlier, unrelated command does not mask the gate, and a later ``set -e``
re-arms a previous ``set +e``. Executable Make commands are recognised with
the same shared parser as :mod:`workflow_gate_make`, so printed text such as
``echo make lint`` is not mistaken for the gate.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

from workflow_gate_lexer import commands, unquoted
from workflow_gate_make import runs_target
from workflow_gate_operators import gate_operators
from workflow_gate_shell_state import shell_states


def masks_failure(
    script: str,
    target: str,
    *,
    pipefail_default: bool = False,
    errexit_default: bool = True,
) -> bool:
    r"""Report whether *script* hides a failure of the make *target* command.

    Parameters
    ----------
    script : str
        The step's ``run`` text.
    target : str
        The Make target whose failure must reach the step.
    pipefail_default : bool
        Whether the effective shell starts with ``pipefail`` enabled.
    errexit_default : bool
        Whether the effective shell starts with ``errexit`` enabled.

    Returns
    -------
    bool
        Whether a fallback, disabled errexit, non-final AND list, or an
        unguarded pipeline attached to the make command hides its failure.

    Examples
    --------
    >>> masks_failure("make lint || true", "lint")
    True
    >>> masks_failure("make lint | tee out", "lint", pipefail_default=True)
    False
    >>> masks_failure("echo make lint || true\nmake lint", "lint")
    False
    >>> masks_failure("make lint && echo ok\necho done", "lint")
    True
    >>> masks_failure("make lint && echo ok", "lint")
    False
    >>> masks_failure("set +e\nmake lint", "lint")
    True
    >>> masks_failure("(set -o pipefail; true)\nmake lint | tee out", "lint")
    True
    >>> masks_failure("make \\\n    lint || true", "lint")
    True
    """
    code = unquoted(script)
    all_commands = commands(code)
    for index, command in enumerate(all_commands):
        if not runs_target(command, target):
            continue
        errexit, pipefail = shell_states(
            code[: command.start],
            errexit=errexit_default,
            pipefail=pipefail_default,
            scope=command.scope,
        )
        operators = gate_operators(all_commands, index, errexit=errexit)
        if operators.masks(pipefail=pipefail):
            return True
    return False
