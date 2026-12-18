"""Which workflow step actually executes a Make target.

A workflow's ``run`` text is shell, not a call graph: a target can appear in
an echo, a comment, a dry run, or a different recipe whose name merely starts
with the target. The script is first folded into shell words and simple
commands, then only a command whose executable word is ``make`` is considered.
Leading variable assignments are allowed, and Make's own options are parsed so
that a dry-run option or an assignment value cannot be mistaken for the target.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ

from workflow_gate_conditions import step_execution_evidence
from workflow_gate_lexer import Command, commands, unquoted

#: A shell word that assigns a variable for the command it prefixes.
_ASSIGNMENT: typ.Final[re.Pattern[str]] = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*=")

#: Long Make options that print, query, or touch instead of running recipes.
_DRY_RUN_LONG: typ.Final[frozenset[str]] = frozenset(
    {"--dry-run", "--just-print", "--recon", "--question", "--touch"}
)

#: Short Make option letters that print, query, or touch instead of running.
_DRY_RUN_SHORT: typ.Final[frozenset[str]] = frozenset("nqt")

#: Make short options that consume the rest of their word or the next word.
_SHORT_ARGUMENT: typ.Final[frozenset[str]] = frozenset("CfIjoOW")

#: The letters GNU Make accepts as short options.
_SHORT_OPTIONS: typ.Final[frozenset[str]] = frozenset("bBCdefhiIjklLmnopqrsStvwW")

#: Long Make options that take a separate word when not written with `=`.
_LONG_ARGUMENT: typ.Final[frozenset[str]] = frozenset(
    {
        "--directory",
        "--file",
        "--makefile",
        "--include-dir",
        "--old-file",
        "--assume-old",
        "--what-if",
        "--new-file",
        "--assume-new",
        "--eval",
    }
)


def _short_option(word: str) -> tuple[bool, bool]:
    """Return whether *word* needs the next word, and whether it is a dry run.

    Parameters
    ----------
    word : str
        One argument word beginning with a single hyphen.

    Returns
    -------
    tuple of bool
        Whether the following word is this option's argument, and whether the
        option asks Make not to run recipes.

    Examples
    --------
    >>> _short_option("-n")
    (False, True)
    >>> _short_option("-kn")
    (False, True)
    >>> _short_option("-j8")
    (False, False)
    >>> _short_option("-Cdir")
    (False, False)
    >>> _short_option("-f")
    (True, False)
    """
    takes_next = False
    letters = word[1:]
    for position, letter in enumerate(letters):
        if letter not in _SHORT_OPTIONS:
            break
        if letter in _SHORT_ARGUMENT:
            takes_next = position == len(letters) - 1
            break
        if letter in _DRY_RUN_SHORT:
            return False, True
    return takes_next, False


def _make_arguments(words: typ.Sequence[str]) -> tuple[bool, tuple[str, ...]]:
    """Return whether the command executes Make and its goal words.

    Parameters
    ----------
    words : sequence of str
        The simple command's words.

    Returns
    -------
    tuple of bool and tuple of str
        Whether the command is an executing Make invocation, and the non-option
        goal words it passes to Make.

    Examples
    --------
    >>> _make_arguments(("make", "lint"))
    (True, ('lint',))
    >>> _make_arguments(("BUILD_STANDARD=0", "make", "lint"))
    (True, ('lint',))
    >>> _make_arguments(("make", "-n", "lint"))
    (False, ())
    >>> _make_arguments(("make", "-kn", "lint"))
    (False, ())
    >>> _make_arguments(("make", "lint", "RUSTFLAGS=-Dwarnings"))
    (True, ('lint',))
    >>> _make_arguments(("make", "GATE=lint"))
    (True, ())
    >>> _make_arguments(("echo", "make", "lint"))
    (False, ())
    """
    index = 0
    while index < len(words) and _ASSIGNMENT.match(words[index]):
        index += 1
    if index >= len(words) or words[index] != "make":
        return False, ()
    return _parse_make_tail(words[index + 1 :])


def _is_option(word: str) -> bool:
    """Report whether *word* is a Make option rather than a goal or assignment.

    Examples
    --------
    >>> _is_option("-n")
    True
    >>> _is_option("--dry-run")
    True
    >>> _is_option("RUSTFLAGS=-Dwarnings")
    False
    >>> _is_option("lint")
    False
    """
    if word.startswith("--"):
        return True
    return word.startswith("-") and len(word) > 1 and "=" not in word


def _option_action(word: str) -> tuple[bool, bool]:
    """Return whether an option takes the next word, and whether it is dry-run.

    Examples
    --------
    >>> _option_action("-n")
    (False, True)
    >>> _option_action("-kn")
    (False, True)
    >>> _option_action("-j8")
    (False, False)
    >>> _option_action("--dry-run")
    (False, True)
    >>> _option_action("--jobs=4")
    (False, False)
    >>> _option_action("--file")
    (True, False)
    """
    if word.startswith("--"):
        name, separator, _value = word.partition("=")
        if name in _DRY_RUN_LONG:
            return False, True
        return not separator and name in _LONG_ARGUMENT, False
    return _short_option(word)


def _option_state(word: str, options: bool) -> tuple[bool, bool, bool, bool]:
    """Return the option handling for one Make argument word.

    The four results are whether the word was an option, whether it is a dry
    run, whether it consumes the next word, and whether options remain active
    after it.

    Examples
    --------
    >>> _option_state("-n", True)
    (True, True, False, True)
    >>> _option_state("--", True)
    (True, False, False, False)
    >>> _option_state("-f", True)
    (True, False, True, True)
    >>> _option_state("-n", False)
    (False, False, False, False)
    >>> _option_state("lint", True)
    (False, False, False, True)
    """
    if not options:
        return False, False, False, False
    if word == "--":
        return True, False, False, False
    if not _is_option(word):
        return False, False, False, True
    takes_next, dry_run = _option_action(word)
    return True, dry_run, takes_next, True


def _is_goal(word: str) -> bool:
    """Report whether *word* is a Make goal rather than an assignment.

    Examples
    --------
    >>> _is_goal("lint")
    True
    >>> _is_goal("RUSTFLAGS=-Dwarnings")
    False
    """
    return not _ASSIGNMENT.match(word)


def _parse_make_tail(
    words: typ.Sequence[str],
) -> tuple[bool, tuple[str, ...]]:
    """Parse Make's options and goals, returning execution and goal words.

    Examples
    --------
    >>> _parse_make_tail(("lint",))
    (True, ('lint',))
    >>> _parse_make_tail(("-n", "lint"))
    (False, ())
    >>> _parse_make_tail(("--", "-n"))
    (True, ('-n',))
    >>> _parse_make_tail(("-C", "lint", "build"))
    (True, ('build',))
    """
    executing = True
    options = True
    skip_next = False
    goals: list[str] = []
    for word in words:
        if skip_next:
            skip_next = False
            continue
        handled, dry_run, skip_next, options = _option_state(word, options)
        if handled:
            executing = executing and not dry_run
        elif _is_goal(word):
            goals.append(word)
    return executing, tuple(goals) if executing else ()


def runs_target(command: Command, target: str) -> bool:
    """Report whether *command* executes Make for *target*.

    Parameters
    ----------
    command : Command
        One lexed simple command.
    target : str
        The Make target that must run.

    Returns
    -------
    bool
        Whether the command is an executing Make invocation naming *target*.

    Examples
    --------
    >>> from workflow_gate_lexer import commands
    >>> [runs_target(command, "lint") for command in commands("make lint")]
    [True]
    >>> [runs_target(command, "lint") for command in commands("echo make lint")]
    [False]
    """
    executing, goals = _make_arguments(command.words)
    return executing and target in goals


def gate_commands(code: str, target: str) -> list[Command]:
    """Return the executable Make commands that name *target*.

    Parameters
    ----------
    code : str
        The unquoted script text.
    target : str
        The Make target that must run.

    Returns
    -------
    list of Command
        Each executing Make command for *target*, in source order.

    Examples
    --------
    >>> [command.words for command in gate_commands("make lint", "lint")]
    [('make', 'lint')]
    >>> gate_commands("echo make lint || true", "lint")
    []
    """
    return [command for command in commands(code) if runs_target(command, target)]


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

    The target must be a goal word of the Make command, so a longer target,
    an assignment value, or printed text is not accepted. A dry run is not
    execution either, and a command split over a backslash continuation still
    joins into one invocation.

    >>> _first_running([{"run": "make lint-whitaker-windows-extra"}], "lint-whitaker-windows", {}) is None
    True
    >>> _first_running([{"run": "make -n lint-whitaker-windows"}], "lint-whitaker-windows", {}) is None
    True
    >>> _first_running([{"run": "make -kn lint-whitaker-windows"}], "lint-whitaker-windows", {}) is None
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
    >>> _first_running([{"run": "make lint-whitaker-windows RUSTFLAGS=-Dwarnings"}], "lint-whitaker-windows", {})
    0
    >>> _first_running([{"run": "make \\\\\\n    lint-whitaker-windows"}], "lint-whitaker-windows", {})
    0
    """
    for index, step in enumerate(steps):
        code = unquoted(str(step.get("run", "")))
        if gate_commands(code, target) and step_execution_evidence(step, cell):
            return index
    return None
