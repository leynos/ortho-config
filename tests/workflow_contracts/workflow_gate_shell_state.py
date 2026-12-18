"""Shell policy and option state for the Windows complexity gate contract.

GitHub runs a Linux step with an unspecified shell as ``bash -e {0}`` (no
``pipefail``), while an explicit ``shell: bash`` enables it. A job
``defaults.run.shell`` applies when a step names none. A custom shell command
is parsed as a Bash argument vector: its options set the initial errexit and
pipefail state, and a ``+o pipefail`` or missing ``-e`` is honoured because
GitHub passes custom shell options through unchanged.

A step may then change that state with top-level ``set`` commands. Those are
replayed in order on the script's top-level commands only: a ``set`` inside a
subshell or a parenthesised group does not change the parent shell, and a
``set`` that is merely an argument to another command prints text rather than
changing options. Option parsing stops at ``--`` or the first positional
operand, and combined options such as ``set -euxo pipefail`` are supported.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import dataclasses
import shlex
import typing as typ

from workflow_gate_lexer import Command, commands, unquoted


@dataclasses.dataclass(frozen=True)
class ShellPolicy:
    """The effective shell's initial errexit and pipefail state.

    Attributes
    ----------
    errexit : bool
        Whether a failing command ends the script by default.
    pipefail : bool
        Whether a pipeline reports a failing stage rather than only its last.
    """

    errexit: bool
    pipefail: bool


def _shell_text(
    step: typ.Mapping[str, object], job: typ.Mapping[str, object] | None
) -> str | None:
    """Return the effective shell command for *step*, if one is named."""
    shell = step.get("shell")
    if shell is None:
        shell = _job_shell(job)
    if shell is None:
        return None
    return str(shell).strip()


def _job_shell(job: typ.Mapping[str, object] | None) -> object:
    """Return the job's ``defaults.run.shell`` value, or ``None`` if absent.

    Parsed workflow YAML can have a malformed shape at any level; a missing or
    wrongly typed component behaves like an absent default shell.

    Examples
    --------
    >>> _job_shell({"defaults": {"run": {"shell": "bash"}}})
    'bash'
    >>> _job_shell(None) is None
    True
    """
    if job is None:
        return None
    defaults = job.get("defaults")
    if not isinstance(defaults, dict):
        return None
    run = defaults.get("run")
    if not isinstance(run, dict):
        return None
    return run.get("shell")


def shell_policy(
    step: typ.Mapping[str, object], job: typ.Mapping[str, object] | None = None
) -> ShellPolicy:
    """Return the effective shell's starting policy for *step*.

    Parameters
    ----------
    step : Mapping
        The parsed step.
    job : Mapping or None
        The parsed job whose defaults apply.

    Returns
    -------
    ShellPolicy
        Whether the shell starts with errexit and pipefail enabled.

    Examples
    --------
    >>> shell_policy({"run": "make lint"})
    ShellPolicy(errexit=True, pipefail=False)
    >>> shell_policy({"run": "make lint", "shell": "bash"})
    ShellPolicy(errexit=True, pipefail=True)
    >>> shell_policy({"run": "make lint", "shell": "bash -e {0}"})
    ShellPolicy(errexit=True, pipefail=False)
    >>> shell_policy(
    ...     {"run": "make lint"}, {"defaults": {"run": {"shell": "bash"}}}
    ... )
    ShellPolicy(errexit=True, pipefail=True)
    """
    text = _shell_text(step, job)
    if text is None:
        return ShellPolicy(errexit=True, pipefail=False)
    if text == "bash":
        return ShellPolicy(errexit=True, pipefail=True)
    return _custom_shell_policy(text)


def _custom_shell_policy(text: str) -> ShellPolicy:
    """Return the starting policy for a custom shell command line.

    Examples
    --------
    >>> _custom_shell_policy("bash -euo pipefail {0}")
    ShellPolicy(errexit=True, pipefail=True)
    >>> _custom_shell_policy("bash -e +o pipefail {0}")
    ShellPolicy(errexit=True, pipefail=False)
    >>> _custom_shell_policy("bash {0}")
    ShellPolicy(errexit=False, pipefail=False)
    """
    words = _shell_words(text)
    policy = ShellPolicy(errexit=False, pipefail=False)
    index = 1
    while index < len(words):
        word = words[index]
        index += 1
        if word == "--" or not word.startswith(("-", "+")):
            break
        if not word.startswith("--"):
            policy, index = _apply_shell_option(policy, word, words, index)
    return policy


def _shell_words(text: str) -> list[str]:
    """Split a custom shell command into words, keeping bracket groups whole.

    Examples
    --------
    >>> _shell_words("bash -euo pipefail {0}")
    ['bash', '-euo', 'pipefail', '{0}']
    >>> _shell_words("bash 'unterminated")
    []
    """
    try:
        return shlex.split(text)
    except ValueError:
        return []


def _apply_shell_option(
    policy: ShellPolicy,
    word: str,
    words: typ.Sequence[str],
    index: int,
) -> tuple[ShellPolicy, int]:
    """Apply one custom-shell option word to *policy*.

    The sign governs every option in the word. The letter ``o`` takes the next
    word as its name, or the rest of the word when attached to it.

    Examples
    --------
    >>> _apply_shell_option(
    ...     ShellPolicy(False, False), "-euo", ["bash", "-euo", "pipefail"], 2
    ... )
    (ShellPolicy(errexit=True, pipefail=True), 3)
    """
    sign_on = word[0] != "+"
    letters = word[1:]
    errexit, pipefail = policy.errexit, policy.pipefail
    while letters:
        letter = letters[0]
        letters = letters[1:]
        if letter == "o":
            name, letters, index = _option_operand(letters, words, index)
            if name == "pipefail":
                pipefail = sign_on
            if name == "errexit":
                errexit = sign_on
        elif letter == "e":
            errexit = sign_on
    return ShellPolicy(errexit=errexit, pipefail=pipefail), index


def _option_operand(
    letters: str, words: typ.Sequence[str], index: int
) -> tuple[str, str, int]:
    """Return the name consumed by ``o``, the leftover letters and the index.

    Examples
    --------
    >>> _option_operand("", ["bash", "-euo", "pipefail"], 2)
    ('pipefail', '', 3)
    >>> _option_operand("errexit", ["bash", "-oerrexit"], 2)
    ('errexit', '', 2)
    """
    if letters:
        return letters, "", index
    if index < len(words):
        return words[index], "", index + 1
    return "", "", index


def shell_states(
    before: str,
    *,
    errexit: bool = True,
    pipefail: bool = False,
    scope: tuple[int, ...] = (),
) -> tuple[bool, bool]:
    """Return the errexit and pipefail state after top-level ``set`` commands.

    Only commands at the gate's scopes (the gate's own scope and its enclosing
    scopes) are replayed, and only when their executable word is exactly
    ``set``. A command inside a subshell cannot change the parent shell's
    options, and a command in a sibling subshell cannot affect the gate.

    Examples
    --------
    >>> shell_states("set +e\\nset -e\\n", pipefail=False)
    (True, False)
    >>> shell_states("set -euxo pipefail\\n", pipefail=False)
    (True, True)
    >>> shell_states("(set -o pipefail; true)\\n", pipefail=False)
    (True, False)
    >>> shell_states("echo set -o pipefail\\n", pipefail=False)
    (True, False)
    >>> shell_states("set -- -o pipefail\\n", pipefail=False)
    (True, False)
    """
    state = (errexit, pipefail)
    for command in _set_commands(before, scope):
        for token, name in _options(list(command.words[1:])):
            state = _apply(state, token, name)
    return state


def _set_commands(
    before: str, scope: tuple[int, ...]
) -> typ.Iterator[Command]:
    """Yield the ``set`` commands whose options affect a gate at *scope*.

    Examples
    --------
    >>> [command.words for command in _set_commands("set +e\\nmake lint", ())]
    [('set', '+e')]
    >>> list(_set_commands("(set -e)\\n", ()))
    []
    """
    for command in commands(unquoted(before)):
        if not _scope_applies(command.scope, scope):
            continue
        if command.words[:1] == ("set",):
            yield command


def _scope_applies(
    command_scope: tuple[int, ...], gate_scope: tuple[int, ...]
) -> bool:
    """Report whether *command_scope* is the gate's scope or an enclosing one."""
    return (
        len(command_scope) <= len(gate_scope)
        and gate_scope[: len(command_scope)] == command_scope
    )


def _options(
    words: typ.Sequence[str],
) -> typ.Iterator[tuple[str, str | None]]:
    """Yield each ``set`` option token and the option name that follows it.

    Bash stops option parsing at ``--`` or the first word that does not begin
    with ``-`` or ``+``, so later words are positional parameters, not options.

    Examples
    --------
    >>> list(_options(["-euo", "pipefail", "x"]))
    [('-euo', 'pipefail')]
    >>> list(_options(["--", "-o", "pipefail"]))
    []
    >>> list(_options(["arg", "-o", "pipefail"]))
    []
    """
    index = 0
    while index < len(words):
        token = words[index]
        if not _is_set_option(token):
            return
        name = _option_name(words, index, token)
        yield token, name
        index += 2 if name is not None else 1


def _is_set_option(token: str) -> bool:
    """Report whether *token* is a valid ``set`` option word.

    Examples
    --------
    >>> _is_set_option("-euo")
    True
    >>> _is_set_option("--")
    False
    >>> _is_set_option("-e=1")
    False
    """
    if token == "--":
        return False
    if not token.startswith(("-", "+")):
        return False
    return len(token) > 1 and all(character.isalpha() for character in token[1:])


def _option_name(
    words: typ.Sequence[str], index: int, token: str
) -> str | None:
    """Return the option name consumed by *token*, if it takes one.

    Examples
    --------
    >>> _option_name(["-euo", "pipefail"], 0, "-euo")
    'pipefail'
    >>> _option_name(["-eux"], 0, "-eux") is None
    True
    """
    return (
        words[index + 1]
        if "o" in token[1:] and index + 1 < len(words)
        else None
    )


def _apply(
    state: tuple[bool, bool], token: str, name: str | None
) -> tuple[bool, bool]:
    """Apply one ``-x``/``+x`` token and optional named option to *state*.

    Examples
    --------
    >>> _apply((True, False), "+o", "pipefail")
    (True, False)
    >>> _apply((False, False), "-e", None)
    (True, False)
    """
    errexit, pipefail = state
    sign_on = token[0] != "+"
    if "e" in token[1:] or name == "errexit":
        errexit = sign_on
    if name == "pipefail":
        pipefail = sign_on
    return errexit, pipefail
