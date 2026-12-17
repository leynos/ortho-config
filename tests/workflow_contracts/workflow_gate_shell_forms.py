"""Shell forms that decide whether a Make target's failure reaches the job.

`gate_violations` asks one question of a step's ``run`` text: can the make
command that runs the gate still fail the step? The forms below answer no,
and each hides a failure of *that command*:

- a ``||`` fallback attached to the make command, because the fallback runs and
  its status becomes the command's, so `make lint || echo failed` reports
  success;
- ``set +e`` in effect at the make command, because a failing status is then
  ignored;
- a pipeline from the make command while ``pipefail`` is off, because the pipe
  reports the last stage's status.

GitHub runs an unspecified Linux shell as ``bash -e {0}`` without
``pipefail``, while an explicit ``shell: bash`` enables it. The caller passes
that effective policy, and a ``set -o pipefail`` or ``set +o pipefail`` in the
script overrides it in order, so a later restore is honoured. The check is
scoped to the make command's own AND-OR list: a ``|| true`` on an earlier,
unrelated command does not mask the gate, and a later ``set -e`` re-arms a
previous ``set +e``.

Quoted spans and comments never run, so a ``|| true`` inside either is not a
fallback. Escapes are honoured inside double quotes, so an escaped quote there
does not end the span early; inside single quotes a backslash is literal, as
bash treats it.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ

from workflow_gate_operators import gate_operators
from workflow_gate_shell_state import shell_states

#: The gate's own make command. The target must be a complete argument after
#: any options and before a shell boundary, so a variable assignment such as
#: `GATE=lint`, a longer target such as `other-lint`, or a suffix such as
#: `lint.extra` or `lint=1` does not match.
GATE_COMMAND: typ.Final[str] = (
    r"(?<![\w-])make\b[^\n;&]*?\s{target}(?=$|[\s;&|)<>])"
)


def unquoted(script: str) -> str:
    """Return *script* with quoted spans and comments removed.

    A quoted span is replaced by a single word character, so it joins the
    unquoted text around it as shell does: `lint'.extra'` stays one word and
    does not match the target `lint`. A comment keeps its terminating newline,
    so a command on the next line stays at a command boundary. An escaped
    character inside a double-quoted string is kept as a pair, so an escaped
    quote does not end the string.

    Parameters
    ----------
    script : str
        A step's ``run`` text.

    Returns
    -------
    str
        The executable text, with the data removed.

    Examples
    --------
    >>> unquoted("echo hi")
    'echo hi'
    >>> unquoted("echo 'a || true' && make lint")
    'echo _ && make lint'
    >>> unquoted("make lint  # || true")
    'make lint   '
    >>> unquoted("echo hi # note\\nmake lint")
    'echo hi \\nmake lint'
    """
    out: list[str] = []
    index = 0
    while index < len(script):
        piece = _unexecuted_piece(script, index)
        if piece is None:
            out.append(script[index])
            index += 1
            continue
        text, index = piece
        out.append(text)
    return "".join(out)


def _unexecuted_piece(script: str, index: int) -> tuple[str, int] | None:
    """Return the data starting at *index*, or ``None`` for executable text.

    Parameters
    ----------
    script : str
        The whole text.
    index : int
        The position to test.

    Returns
    -------
    tuple of str and int or None
        The replacement text and the index just past the data, or ``None``
        when the character at *index* is executable.

    Examples
    --------
    >>> _unexecuted_piece("'abc' rest", 0)
    ('_', 5)
    >>> _unexecuted_piece("x rest", 0) is None
    True
    """
    character = script[index]
    if character == "\\" and index + 1 < len(script):
        return script[index : index + 2], index + 2
    if character in "'\"":
        return "_", _skip(script, index, character)
    if character == "#" and starts_comment(script, index):
        end = _skip(script, index, "\n")
        if end > index and script[end - 1] == "\n":
            return "\n", end
        return " ", end
    return None


def starts_comment(script: str, index: int) -> bool:
    """Report whether the `#` at *index* begins a shell comment.

    Bash begins a comment only at the start of a word, so `${x#y}` is not one.

    Parameters
    ----------
    script : str
        The whole text.
    index : int
        Where the `#` sits.

    Returns
    -------
    bool
        Whether everything from here is comment text.

    Examples
    --------
    >>> starts_comment("a # b", 2)
    True
    >>> starts_comment("${x#y}", 3)
    False
    """
    return index == 0 or script[index - 1].isspace()


def _skip(script: str, start: int, terminator: str) -> int:
    """Return the index just past *terminator*.

    A backslash escapes a closing quote only inside double quotes. Bash treats
    a backslash inside ordinary single quotes as a literal character, so
    ``'C:\\'`` ends at that quote; treating the backslash as an escape would
    swallow the rest of the script, including a following Make command.
    Comments and single-quoted spans therefore have no escape handling.

    Parameters
    ----------
    script : str
        The whole text.
    start : int
        Where the span opens.
    terminator : str
        The character that ends it; `"\\n"` means "to end of line".

    Returns
    -------
    int
        The index just past the terminator, or the text's end.

    Examples
    --------
    >>> _skip("'C:\\\\' rest", 0, "'")
    5
    >>> _skip('"a \\\\" b" rest', 0, '"')
    8
    """
    index = start + 1
    while index < len(script):
        if terminator == '"' and script[index] == "\\":
            index += 2
            continue
        if script[index] == terminator:
            return index + 1
        index += 1
    return len(script)


def masks_failure(
    script: str, target: str, *, pipefail_default: bool = False
) -> bool:
    """Report whether *script* hides a failure of the make *target* command.

    Parameters
    ----------
    script : str
        The step's ``run`` text.
    target : str
        The Make target whose failure must reach the step.
    pipefail_default : bool
        Whether the effective shell starts with ``pipefail`` enabled.

    Returns
    -------
    bool
        Whether a fallback, `set +e`, or an unguarded pipeline attached to the
        make command hides its failure.

    Examples
    --------
    >>> masks_failure("make lint || true", "lint")
    True
    >>> masks_failure("make lint || echo failed", "lint")
    True
    >>> masks_failure("make lint | tee out", "lint")
    True
    >>> masks_failure("make lint | tee out", "lint", pipefail_default=True)
    False
    >>> masks_failure("set +o pipefail\\nmake lint | tee out", "lint")
    True
    >>> masks_failure("set +o pipefail\\nset -o pipefail\\nmake lint | tee out", "lint")
    False
    >>> masks_failure("echo ok || true\\nmake lint", "lint")
    False
    >>> masks_failure("echo ok || true && make lint", "lint")
    False
    >>> masks_failure("make lint && echo ok || true", "lint")
    True
    >>> masks_failure("make lint && (echo ok || true)", "lint")
    False
    >>> masks_failure("set +e\\nmake lint", "lint")
    True
    >>> masks_failure("make lint  # never || true", "lint")
    False
    >>> masks_failure('echo "a \\\\" || true"\\nmake lint', "lint")
    False
    >>> masks_failure("echo 'C:\\\\'\\nmake lint || true", "lint")
    True
    """
    code = unquoted(script)
    pattern = re.compile(GATE_COMMAND.format(target=re.escape(target)))
    for match in pattern.finditer(code):
        fallback, pipe = gate_operators(code, match.start(), match.end())
        if fallback:
            return True
        before = code[: match.start()]
        errexit, pipefail = shell_states(before, pipefail=pipefail_default)
        if not errexit:
            return True
        if pipe and not pipefail:
            return True
    return False
