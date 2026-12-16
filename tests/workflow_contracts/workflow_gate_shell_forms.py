"""Shell forms that decide whether a Make target's failure reaches the job.

`gate_violations` asks one question of a step's ``run`` text: can the recipe's
non-zero status still fail the step? Most forms answer yes. Three answer no,
and each hides a failure differently:

- any ``||`` fallback, because the fallback runs and its status becomes the
  step's, so `make lint || echo failed` reports success;
- ``set +e``, because every later status is ignorable;
- a bare pipeline, because a pipe reports the last stage's status, not the
  recipe's — `set -o pipefail` is what makes the pipeline propagate.

A comment or a quoted span never runs, so a ``|| true`` inside either is not
a fallback. The forms are recognised with quotes and comments removed first.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ

#: A shell form that turns the step's own failure into success. Any `||`
#: fallback does: `make lint || echo failed` runs `echo`, which exits 0, so
#: the step reports success. `set +e` makes every later status ignorable.
MASKING_FORM: typ.Final[re.Pattern[str]] = re.compile(
    r"\|\|(?!=)|(?<![\w-])set\s+\+e(?![\w-])"
)

#: Text a shell never executes: a comment and a quoted span. Masking is
#: searched in the script with these removed, so `echo "|| true"` and a note
#: that mentions `set +e` are not mistaken for the forms themselves.
UNEXECUTED: typ.Final[re.Pattern[str]] = re.compile(r"'[^']*'|\"[^\"]*\"|(?<!\S)#[^\n]*")

#: A pipe that ends a command, which reports the last stage's status unless
#: `pipefail` is set. `|` inside `||` is excluded, and so is `>&` redirection.
PIPELINE: typ.Final[re.Pattern[str]] = re.compile(r"(?<![|&>])\|(?![|=])")

#: The option that makes a pipeline report the first failing stage, whether
#: written `set -o pipefail` or folded into a combined `set -euxo pipefail`.
PIPEFAIL: typ.Final[re.Pattern[str]] = re.compile(
    r"(?<![\w-])set\s+-\w*o\s+[\w-]*pipefail(?![\w-])"
)


def masks_failure(script: str) -> bool:
    """Report whether *script* is written so the gate cannot fail the step.

    Parameters
    ----------
    script : str
        The step's ``run`` text.

    Returns
    -------
    bool
        Whether a fallback, `set +e`, or an unguarded pipeline hides a
        failure.

    Examples
    --------
    >>> masks_failure("make lint || true")
    True
    >>> masks_failure("make lint || echo failed")
    True
    >>> masks_failure("make lint | tee out")
    True
    >>> masks_failure("set -o pipefail\\nmake lint | tee out")
    False
    >>> masks_failure("set -euxo pipefail\\nmake lint | tee out")
    False
    >>> masks_failure('echo "|| true"')
    False
    >>> masks_failure("make lint  # never || true")
    False
    """
    code = UNEXECUTED.sub(" ", script)
    if MASKING_FORM.search(code):
        return True
    return bool(PIPELINE.search(code)) and not PIPEFAIL.search(code)
