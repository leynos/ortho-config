"""Shell operators that decide whether a gate command's failure is masked.

A ``|| true`` masks the Make command it follows, a pipeline whose shell lacks
``pipefail`` reports the last stage's status, and Bash ignores ``errexit`` for
a command inside a non-final AND list. The last case only masks the step when
another command runs after the list: if the unsuccessful list is the script's
final status, the step still fails.

Grouping is part of the answer. A fallback inside a later parenthesised group
does not catch the gate, and the gate's pipeline is judged through its final
stage. :mod:`workflow_gate_lexer` supplies the simple commands and their scope
paths, so the analysis asks about the command that actually runs rather than
about text that spells its name.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import dataclasses
import typing as typ

from workflow_gate_lexer import Command

#: Operators that join pipelines into one AND-OR list.
_CHAIN: typ.Final[frozenset[str]] = frozenset({"&&", "||"})


@dataclasses.dataclass(frozen=True)
class GateOperators:
    """How the operators around a gate command affect its failure status.

    Attributes
    ----------
    fallback : bool
        A ``||`` fallback attaches to the gate's list at or after the gate.
    piped : bool
        The gate feeds a later pipeline stage, so its failure is hidden unless
        the shell enables ``pipefail``.
    masked_by_list : bool
        A later command, a background terminator, or a non-final AND list lets
        the step finish after the gate fails.
    """

    fallback: bool
    piped: bool
    masked_by_list: bool

    def masks(self, *, pipefail: bool) -> bool:
        """Report whether any operator or list rule hides the gate failure.

        Parameters
        ----------
        pipefail : bool
            Whether ``pipefail`` is in effect at the gate command.

        Returns
        -------
        bool
            Whether the gate's failure can be masked.

        Examples
        --------
        >>> GateOperators(False, True, False).masks(pipefail=False)
        True
        >>> GateOperators(False, True, False).masks(pipefail=True)
        False
        >>> GateOperators(True, False, False).masks(pipefail=True)
        True
        """
        return self.fallback or self.masked_by_list or (self.piped and not pipefail)


def gate_operators(
    all_commands: typ.Sequence[Command], index: int, *, errexit: bool
) -> GateOperators:
    """Return the operator analysis for ``all_commands[index]``.

    Parameters
    ----------
    all_commands : sequence of Command
        Every lexed simple command in the script.
    index : int
        The gate command's index in *all_commands*.
    errexit : bool
        Whether ``errexit`` is in effect when the gate command runs.

    Returns
    -------
    GateOperators
        Whether a fallback attaches, whether the gate is piped, and whether a
        later command or list rule lets the step ignore the failure.

    Examples
    --------
    >>> from workflow_gate_lexer import commands
    >>> found = commands("make lint && echo ok")
    >>> gate_operators(found, 0, errexit=True)
    GateOperators(fallback=False, piped=False, masked_by_list=False)
    >>> later = commands("make lint && echo ok\\necho done")
    >>> gate_operators(later, 0, errexit=True).masked_by_list
    True
    >>> piped = commands("make lint | tee out")
    >>> (gate_operators(piped, 0, errexit=True).piped,
    ...  gate_operators(piped, 0, errexit=True).masks(pipefail=True))
    (True, False)
    >>> fallback = commands("echo a || true && make lint")
    >>> gate_operators(fallback, 1, errexit=True).fallback
    False
    """
    gate = all_commands[index]
    pipelines = _scope_pipelines(all_commands, gate.scope)
    gate_pipeline = _pipeline_holding(pipelines, index)
    list_end = _list_end(all_commands, pipelines, gate_pipeline)
    has_later = _has_later_command(all_commands, index, list_end, pipelines)
    masked_by_list = _list_masks(
        gate_terminator=_terminator(all_commands, pipelines[gate_pipeline]),
        list_terminator=_terminator(all_commands, pipelines[list_end]),
        has_later=has_later,
        errexit=errexit,
    )
    return GateOperators(
        fallback=_has_fallback(all_commands, pipelines, gate_pipeline, list_end),
        piped=gate.after == "|",
        masked_by_list=masked_by_list,
    )


def _scope_pipelines(
    all_commands: typ.Sequence[Command], scope: tuple[int, ...]
) -> list[list[int]]:
    """Return the pipeline groups of commands at *scope*.

    Examples
    --------
    >>> from workflow_gate_lexer import commands
    >>> found = commands("make lint && echo ok")
    >>> _scope_pipelines(found, ())
    [[0], [1]]
    """
    same_indices = [
        position
        for position, command in enumerate(all_commands)
        if command.scope == scope
    ]
    return _pipelines(all_commands, same_indices)


def _pipeline_holding(
    pipelines: typ.Sequence[typ.Sequence[int]], index: int
) -> int:
    """Return the position of the pipeline containing command *index*.

    Examples
    --------
    >>> _pipeline_holding([[0], [1]], 1)
    1
    """
    return next(
        position
        for position, pipeline in enumerate(pipelines)
        if index in pipeline
    )


def _list_end(
    all_commands: typ.Sequence[Command],
    pipelines: typ.Sequence[typ.Sequence[int]],
    start: int,
) -> int:
    """Return the last pipeline in the AND-OR list beginning at *start*.

    Examples
    --------
    >>> from workflow_gate_lexer import commands
    >>> found = commands("make lint && echo ok; true")
    >>> _list_end(found, [[0], [1], [2]], 0)
    1
    """
    end = start
    while end + 1 < len(pipelines) and _terminator(
        all_commands, pipelines[end]
    ) in _CHAIN:
        end += 1
    return end


def _has_fallback(
    all_commands: typ.Sequence[Command],
    pipelines: typ.Sequence[typ.Sequence[int]],
    start: int,
    end: int,
) -> bool:
    """Report whether a ``||`` fallback ends any pipeline in the list.

    Examples
    --------
    >>> from workflow_gate_lexer import commands
    >>> found = commands("make lint || true")
    >>> _has_fallback(found, [[0], [1]], 0, 1)
    True
    """
    return any(
        _terminator(all_commands, pipelines[position]) == "||"
        for position in range(start, end + 1)
    )


def _list_masks(
    *,
    gate_terminator: str | None,
    list_terminator: str | None,
    has_later: bool,
    errexit: bool,
) -> bool:
    """Report whether the list structure lets the step ignore a failure.

    Examples
    --------
    >>> _list_masks(
    ...     gate_terminator="&&",
    ...     list_terminator=";",
    ...     has_later=True,
    ...     errexit=True,
    ... )
    True
    >>> _list_masks(
    ...     gate_terminator=None,
    ...     list_terminator=None,
    ...     has_later=False,
    ...     errexit=True,
    ... )
    False
    """
    non_final_and = gate_terminator == "&&"
    background = list_terminator == "&"
    return (non_final_and and has_later) or background or not errexit


def _has_later_command(
    all_commands: typ.Sequence[Command],
    index: int,
    list_end: int,
    pipelines: typ.Sequence[typ.Sequence[int]],
) -> bool:
    """Report whether a command runs after the gate's AND-OR list.

    A command in the same scope after the list counts, and so does a command
    in an enclosing scope once the gate's own group has closed.
    """
    gate = all_commands[index]
    if list_end + 1 < len(pipelines):
        return True
    last_index = pipelines[list_end][-1]
    last_end = all_commands[last_index].end
    return any(
        position > last_index
        and command.start >= last_end
        for position, command in enumerate(all_commands)
        if _scope_allows_later(command.scope, gate.scope)
    )


def _scope_allows_later(
    command_scope: tuple[int, ...], gate_scope: tuple[int, ...]
) -> bool:
    """Report whether a command at *command_scope* is at or above *gate_scope*.

    A command nested in a deeper group is part of a compound element of the
    gate's own list, not a command that runs after it.
    """
    if len(command_scope) <= len(gate_scope):
        return gate_scope[: len(command_scope)] == command_scope
    return False


def _pipelines(
    all_commands: typ.Sequence[Command], same_indices: typ.Sequence[int]
) -> list[list[int]]:
    """Split same-scope command indices into pipeline groups.

    Parameters
    ----------
    all_commands : sequence of Command
        Every lexed simple command.
    same_indices : sequence of int
        The indices of commands at one scope, in source order.

    Returns
    -------
    list of list of int
        One list per pipeline, in source order.
    """
    pipelines: list[list[int]] = []
    current: list[int] = []
    for index in same_indices:
        current.append(index)
        if all_commands[index].after != "|":
            pipelines.append(current)
            current = []
    if current:
        pipelines.append(current)
    return pipelines


def _terminator(
    all_commands: typ.Sequence[Command], pipeline: typ.Sequence[int]
) -> str | None:
    """Return the operator that ends *pipeline*."""
    return all_commands[pipeline[-1]].after
