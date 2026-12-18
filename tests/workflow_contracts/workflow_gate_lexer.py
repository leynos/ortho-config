"""Shell text and simple-command lexing for the Windows gate contract.

A workflow ``run`` body is shell text, not one Make command per line. Quoted
strings and comments never run, a line continuation joins physical lines, and
a command word is only executable when it begins a simple command. This module
removes the data and splits the result into simple commands with their
grouping depth and the operators around them, so the gate readers can ask
about the command that actually runs rather than about any text that spells
its name.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import dataclasses
import re
import typing as typ

#: A shell line continuation: a backslash at the end of a physical line.
_CONTINUATION: typ.Final[re.Pattern[str]] = re.compile(r"\\(?:\r\n|\n)")


@dataclasses.dataclass(frozen=True)
class Command:
    """One simple command with the operators that touch it.

    Attributes
    ----------
    words : tuple of str
        The command's words as they appear after quoted spans are removed.
    scope : tuple of int
        The identities of the grouping scopes the command runs in, outermost
        first. Two commands share state only when one scope path is a prefix
        of the other, and only the earlier command can affect the later one.
    start : int
        The offset of the command's first word in the lexed text.
    end : int
        The offset just past the command's last word in the lexed text.
    before : str or None
        The operator immediately before the command, or ``None`` at the start.
    after : str or None
        The operator immediately after the command, or ``None`` at the end.
    """

    words: tuple[str, ...]
    scope: tuple[int, ...]
    start: int
    end: int
    before: str | None
    after: str | None

    @property
    def depth(self) -> int:
        """Return the command's grouping depth.

        Examples
        --------
        >>> commands("(make lint)")[0].depth
        1
        """
        return len(self.scope)


#: Operators that end one simple command and begin the next.
_OPERATORS: typ.Final[frozenset[str]] = frozenset({";", "\n", "|", "&", "(", ")"})

#: Operators that join simple commands into one AND-OR list.
_CHAIN_OPERATORS: typ.Final[frozenset[str]] = frozenset({"&&", "||", "|"})


def unquoted(script: str) -> str:
    """Return *script* with quoted spans and comments removed.

    A quoted span is replaced by a single word character, so it joins the
    unquoted text around it as shell does: `lint'.extra'` stays one word and
    does not match the target `lint`. A comment keeps its terminating newline,
    so a command on the next line stays at a command boundary. An escaped
    character inside a double-quoted string is kept as a pair, so an escaped
    quote does not end the string. A line continuation outside quotes is
    removed as the shell removes it, joining the lines it spans.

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
    >>> unquoted("make \\\\\\n    lint")
    'make     lint'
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
    if character == "\\":
        return _escaped(script, index)
    if character in "'\"":
        return "_", _skip(script, index, character)
    if character == "#" and starts_comment(script, index):
        return _comment(script, index)
    return None


def _escaped(script: str, index: int) -> tuple[str, int] | None:
    r"""Return the replacement for a backslash at *index*, or ``None``.

    A backslash-newline continuation is removed. Any other backslash and the
    character it escapes are kept as a pair, so an escaped quote is not seen
    as a delimiter. A trailing backslash has nothing to keep.

    Examples
    --------
    >>> _escaped("a\\\nb", 1)
    ('', 3)
    >>> _escaped("a\\\"b", 1)
    ('\\"', 3)
    >>> _escaped("a\\", 1) is None
    True
    """
    match = _CONTINUATION.match(script, index)
    if match is not None:
        return "", match.end()
    if index + 1 < len(script):
        return script[index : index + 2], index + 2
    return None


def _comment(script: str, index: int) -> tuple[str, int]:
    r"""Return the replacement for a comment starting at *index* and its end.

    The terminating newline is kept so the next line begins a command; a
    comment that runs to the end of the text is replaced by a space.

    Examples
    --------
    >>> _comment("a # note\nb", 2)
    ('\n', 9)
    >>> _comment("a # note", 2)
    (' ', 8)
    """
    end = _skip(script, index, "\n")
    if end > index and script[end - 1] == "\n":
        return "\n", end
    return " ", end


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


def commands(code: str) -> list[Command]:
    """Split unquoted script text into simple commands.

    Parameters
    ----------
    code : str
        Executable text, as :func:`unquoted` returns it.

    Returns
    -------
    list of Command
        The commands in source order, with grouping depth and adjacent
        operators.

    Examples
    --------
    >>> [command.words for command in commands("make lint && echo ok")]
    [('make', 'lint'), ('echo', 'ok')]
    >>> commands("make lint && echo ok")[0].after
    '&&'
    >>> [command.depth for command in commands("(echo ok)\\nmake lint")]
    [1, 0]
    >>> [command.words for command in commands("echo make lint")]
    [('echo', 'make', 'lint')]
    """
    found: list[Command] = []
    builder = _CommandBuilder(found)
    index = 0
    while index < len(code):
        operator = _operator_at(code, index)
        if operator is not None:
            builder.operator(operator)
            index += len(operator)
            continue
        character = code[index]
        if character.isspace():
            index += 1
            continue
        start = index
        while index < len(code) and not _delimiter_at(code, index):
            index += 1
        builder.word(code[start:index], start, index)
    builder.finish()
    return found


def _operator_at(code: str, index: int) -> str | None:
    """Return the shell operator at *index*, or ``None`` for an ordinary char."""
    if code.startswith("&&", index) or code.startswith("||", index):
        return code[index : index + 2]
    character = code[index]
    if character in ";\n|()":
        return character
    if character == "&" and _is_background(code, index):
        return "&"
    return None


def _is_background(code: str, index: int) -> bool:
    """Report whether the ``&`` at *index* is a command separator."""
    previous = code[index - 1] if index else ""
    following = code[index + 1] if index + 1 < len(code) else ""
    return previous not in "<>" and following not in ">&"


def _delimiter_at(code: str, index: int) -> bool:
    """Report whether *index* ends a shell word."""
    if code.startswith("&&", index) or code.startswith("||", index):
        return True
    return _operator_at(code, index) is not None or code[index].isspace()


class _CommandBuilder:
    """Accumulate words and operators into :class:`Command` records."""

    def __init__(self, found: list[Command]) -> None:
        """Start with an empty command in the outermost scope."""
        self._found = found
        self._scope: list[int] = []
        self._next_scope = 0
        self._pending: str | None = None
        self._words: list[str] = []
        self._start = 0
        self._end = 0

    def word(self, text: str, start: int, end: int) -> None:
        """Append one word to the command being built."""
        if not self._words:
            self._start = start
        self._words.append(text)
        self._end = end

    def operator(self, operator: str) -> None:
        """Close the current command on *operator* and update grouping scope."""
        if self._words:
            self._flush(operator)
        if operator == "(":
            self._next_scope += 1
            self._scope.append(self._next_scope)
        elif operator == ")" and self._scope:
            self._scope.pop()
        self._pending = operator

    def finish(self) -> None:
        """Flush the final command at the end of the script."""
        if self._words:
            self._flush(None)

    def _flush(self, after: str | None) -> None:
        """Append the accumulated words as one command.

        Parameters
        ----------
        after : str or None
            The operator that terminated the command, or ``None`` at the end.
        """
        self._found.append(
            Command(
                tuple(self._words),
                tuple(self._scope),
                self._start,
                self._end,
                self._pending,
                after,
            )
        )
        self._words.clear()
        self._pending = after

