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

GitHub's default bash shell is ``bash --noprofile --norc -eo pipefail {0}``,
so ``pipefail`` is on unless the script turns it off with ``set +o pipefail``;
a bare pipeline is therefore not masking. The check is scoped to the line that
runs the make command: a ``|| true`` on an earlier, unrelated line does not
mask the gate, and a later ``set -e`` re-arms a previous ``set +e``.

Quoted spans and comments never run, so a ``|| true`` inside either is not a
fallback. Escapes are honoured inside double quotes, so an escaped quote there
does not end the span early; inside single quotes a backslash is literal, as
bash treats it.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ

#: A `||` fallback, which is only masking when it attaches to the make
#: command. `||=` is an assignment, not a fallback.
FALLBACK: typ.Final[re.Pattern[str]] = re.compile(r"\|\|(?!=)")

#: A pipe that is a pipeline separator rather than part of `||` or a
#: redirection such as `>&`.
PIPE: typ.Final[re.Pattern[str]] = re.compile(r"(?<![|&>])\|(?![|=])")

#: A `set` invocation that turns errexit off, such as `set +e` or `set +eu`.
ERREXIT_OFF: typ.Final[re.Pattern[str]] = re.compile(r"(?<![\w-])set\s+\+\w*e(?![\w-])")

#: A `set` invocation that turns errexit back on.
ERREXIT_ON: typ.Final[re.Pattern[str]] = re.compile(
    r"(?<![\w-])set\s+-[\w-]*e(?![\w-])|(?<![\w-])set\s+-o\s+errexit(?![\w-])"
)

#: A `set` invocation that turns the default `pipefail` off.
PIPEFAIL_OFF: typ.Final[re.Pattern[str]] = re.compile(
    r"(?<![\w-])set\s+\+o\s+pipefail(?![\w-])"
)

#: The gate's own make command. The target may follow options or variable
#: assignments, so it is matched as a whole word anywhere up to the next
#: command separator.
GATE_COMMAND: typ.Final[str] = r"(?<![\w-])make\b[^\n;&]*?{target}(?![\w-])"


def unquoted(script: str) -> str:
    """Return *script* with quoted spans and comments replaced by spaces.

    An escaped character inside a double-quoted string is kept as a pair, so
    an escaped quote does not end the string. A comment runs from a `#` at the
    start of a word to the end of its line.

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
    'echo   && make lint'
    >>> unquoted("make lint  # || true")
    'make lint   '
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
    (' ', 5)
    >>> _unexecuted_piece("x rest", 0) is None
    True
    """
    character = script[index]
    if character == "\\" and index + 1 < len(script):
        return script[index : index + 2], index + 2
    if character in "'\"":
        return " ", _skip(script, index, character)
    if character == "#" and starts_comment(script, index):
        return " ", _skip(script, index, "\n")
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


def masks_failure(script: str, target: str) -> bool:
    """Report whether *script* hides a failure of the make *target* command.

    Parameters
    ----------
    script : str
        The step's ``run`` text.
    target : str
        The Make target whose failure must reach the step.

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
    False
    >>> masks_failure("set +o pipefail\\nmake lint | tee out", "lint")
    True
    >>> masks_failure("echo ok || true\\nmake lint", "lint")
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
    match = pattern.search(code)
    if match is None:
        return False
    gate_line = _command_line(code, match.start(), match.end())
    if FALLBACK.search(gate_line):
        return True
    before = code[: match.start()]
    if _errexit_off(before):
        return True
    return bool(PIPE.search(gate_line)) and _pipefail_off(before)


def _command_line(code: str, start: int, end: int) -> str:
    """Return the text of the command that spans *start* to *end*.

    Parameters
    ----------
    code : str
        The unquoted script.
    start : int
        Where the make command begins.
    end : int
        Where the match ends.

    Returns
    -------
    str
        From the preceding `;`/newline to the next one.
    """
    line_start = max(code.rfind("\n", 0, start), code.rfind(";", 0, start)) + 1
    line_end = min(
        index for index in (code.find("\n", end), code.find(";", end), len(code)) if index >= 0
    )
    return code[line_start:line_end]


def _option_state(lines: typ.Iterable[str], pattern: re.Pattern[str]) -> bool:
    """Report whether *pattern* matches the last relevant line.

    Parameters
    ----------
    lines : iterable of str
        The lines before the gate command, in order.
    pattern : Pattern
        The pattern to look for.

    Returns
    -------
    bool
        Whether the last matching line is the most recent one.
    """
    state = False
    for line in lines:
        if pattern.search(line):
            state = True
    return state


def _errexit_off(before: str) -> bool:
    """Report whether errexit is off when *before* ends.

    Parameters
    ----------
    before : str
        The script text before the gate command.

    Returns
    -------
    bool
        Whether a `set +e` is in effect, net of any later `set -e`.
    """
    state = False
    for match in re.finditer(r"(?<![\w-])set\s+[-+][\w-]*", before):
        line = match.group()
        if ERREXIT_OFF.search(line):
            state = True
        elif ERREXIT_ON.search(line):
            state = False
    return state


def _pipefail_off(before: str) -> bool:
    """Report whether the default `pipefail` is off when *before* ends.

    Parameters
    ----------
    before : str
        The script text before the gate command.

    Returns
    -------
    bool
        Whether a `set +o pipefail` appears before the gate command.
    """
    return bool(PIPEFAIL_OFF.search(before))
