"""Require every cargo-binstall install to have a consumer in its own job.

The shared ``setup-rust`` action installs cargo-binstall by default. Most
jobs never run ``cargo binstall``, so the install is pure cost — until the
day it fails. Its installer requires ``unzip``, and the ``windows-latest``
image build of 7 December 2026 stopped providing one on the bash ``PATH``:
run 48810091543's two Windows jobs failed inside ``Setup Rust`` before any
repository code ran, while every job that does not install the tool was
unaffected.

A job that never invokes the tool must not be able to fail for want of it,
so this contract reads each workflow's own ``run`` scripts and counts only
the text a shell would execute. A comment, or an ``echo`` of the command, is
not a consumer. A job that does invoke ``cargo binstall`` keeps the action's
default; every other job that calls the action must pass
``install-binstall: 'false'``. Both directions are checked, so the rule
cannot be satisfied by disabling the install for the one job that needs it.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import pathlib
import re
import typing as typ

from sccache_workflows import SETUP_RUST
from workflow_reading import read_workflows, workflow_jobs

REPOSITORY_ROOT: typ.Final[pathlib.Path] = pathlib.Path(__file__).resolve().parents[2]
WORKFLOWS: typ.Final[pathlib.Path] = REPOSITORY_ROOT / ".github" / "workflows"

#: An invocation of the tool the install exists for. Matched in a step's
#: executable text only: prose, comments and printed text are not consumers.
BINSTALL_INVOCATION: typ.Final[re.Pattern[str]] = re.compile(r"\bcargo\s+binstall\b")

#: The input that decides whether the action installs the tool.
BINSTALL_INPUT: typ.Final[str] = "install-binstall"


def steps(job: typ.Mapping[str, object]) -> list[dict[str, object]]:
    """Return a job's steps that are mappings.

    Parameters
    ----------
    job : Mapping
        One parsed job.

    Returns
    -------
    list of dict
        The step mappings, in declaration order.

    Examples
    --------
    >>> steps({"steps": [{"run": "x"}, "not a step"]})
    [{'run': 'x'}]
    """
    declared = job.get("steps")
    if not isinstance(declared, list):
        return []
    return [step for step in declared if isinstance(step, dict)]


def setup_steps(job: typ.Mapping[str, object]) -> list[dict[str, object]]:
    """Return the job's steps that call the shared Rust setup.

    Parameters
    ----------
    job : Mapping
        One parsed job.

    Returns
    -------
    list of dict
        The ``setup-rust`` steps, in declaration order.

    Examples
    --------
    >>> setup_steps({"steps": [{"uses": "leynos/shared-actions/.github/actions/setup-rust@abc"}]})
    [{'uses': 'leynos/shared-actions/.github/actions/setup-rust@abc'}]
    >>> setup_steps({"steps": [{"run": "make lint"}]})
    []
    """
    return [step for step in steps(job) if str(step.get("uses", "")).startswith(SETUP_RUST)]


def executable_text(script: str) -> str:
    """Return the parts of a shell script a shell would execute.

    Three things are data rather than commands: a single-quoted span, the
    contents of a double-quoted span that is not a command substitution, and
    a comment. Three things are still executed and must survive: a command
    substitution (`"$(cargo …)"` or a backtick), and any text after a `#`
    that is part of a word, as in `${name#pre}`. Dropping an `#` at a word
    boundary and truncating only there is what keeps a parameter expansion
    from hiding a later command.

    Emitting the command substitutions' contents means a script that runs the
    tool inside one is counted as a consumer, which it is. The scan is
    deliberately literal about escapes and nested quotes: where it cannot tell
    data from command it keeps the text, which can only fail the contract,
    never pass an unused install.

    Parameters
    ----------
    script : str
        One step's ``run`` text.

    Returns
    -------
    str
        The text with quoted data and comments removed, one line per input
        line.

    Examples
    --------
    >>> executable_text("cargo binstall -y cargo-x")
    'cargo binstall -y cargo-x'
    >>> executable_text("# cargo binstall -y cargo-x")
    ''
    >>> executable_text("echo 'cargo binstall -y cargo-x'")
    'echo '
    >>> executable_text('result="$(cargo binstall -y cargo-x)"')
    'result= cargo binstall -y cargo-x'
    >>> executable_text("cargo test  # cargo binstall -y cargo-x")
    'cargo test  '
    >>> executable_text("printf '%s' ${name#pre}; cargo binstall -y x")
    'printf  ${name#pre}; cargo binstall -y x'
    """
    kept = [_executable_text_of_line(line) for line in script.splitlines()]
    return "\n".join(kept)


def _executable_text_of_line(line: str) -> str:
    """Return the text of one shell line a shell would execute.

    Parameters
    ----------
    line : str
        One line of a ``run`` script.

    Returns
    -------
    str
        The line with comments and quoted data removed, and the contents of
        any command substitution retained.
    """
    out: list[str] = []
    index = 0
    while index < len(line):
        character = line[index]
        following = line[index + 1] if index + 1 < len(line) else ""
        if character == "\\" and following:
            out.append(character + following)
            index += 2
            continue
        if character == "'":
            index = _skip_single_quote(line, index)
            continue
        if character == '"':
            index = _consume_double_quote(line, index, out)
            continue
        if character == "#" and _starts_comment(line, index):
            break
        out.append(character)
        index += 1
    return "".join(out)


def _starts_comment(line: str, index: int) -> bool:
    """Report whether the ``#`` at *index* begins a shell comment.

    Bash begins a comment only at the start of a word, so `${name#pre}` and
    `a#b` are not comments.

    Parameters
    ----------
    line : str
        The whole line.
    index : int
        Where the ``#`` sits.

    Returns
    -------
    bool
        Whether everything from here is comment text.

    Examples
    --------
    >>> _starts_comment("echo hi  # note", 9)
    True
    >>> _starts_comment("echo ${name#pre}", 11)
    False
    """
    return index == 0 or line[index - 1].isspace()


def _skip_single_quote(line: str, start: int) -> int:
    """Return the index just past a single-quoted span.

    Parameters
    ----------
    line : str
        The whole line.
    start : int
        Where the opening quote sits.

    Returns
    -------
    int
        The index just past the closing quote, or the line's end.
    """
    closing = line.find("'", start + 1)
    return len(line) if closing < 0 else closing + 1


def _consume_double_quote(line: str, start: int, out: list[str]) -> int:
    """Append a double-quoted span's commands to *out* and return its end.

    A ``$(...)`` or backtick inside the span is a command the shell runs, so
    its own text is kept; the rest of the span is data and is dropped. A
    space separates it from surrounding text, so it stays its own word for
    the invocation pattern without the quotes that marked it as data.

    Parameters
    ----------
    line : str
        The whole line.
    start : int
        Where the opening quote sits.
    out : list of str
        The executable text accumulated so far for the line.

    Returns
    -------
    int
        The index just past the closing quote, or the line's end.
    """
    index = start + 1
    while index < len(line):
        character = line[index]
        if character == '"':
            return index + 1
        consumed = _consume_substitution(line, index, out)
        if consumed is not None:
            index = consumed
            continue
        index += 1
    return len(line)


def _consume_substitution(line: str, start: int, out: list[str]) -> int | None:
    """Append a substitution beginning at *start* to *out*, and return its end.

    A substitution is ``$(...)`` or a backtick span; it is a command the shell
    runs, so its own text is kept as executable. Anything else, including a
    backtick or a ``$`` that opens no substitution, returns ``None`` and the
    caller advances by one character.

    Parameters
    ----------
    line : str
        The whole line.
    start : int
        Where the suspected ``$`` or backtick sits.
    out : list of str
        The executable text accumulated so far for the line.

    Returns
    -------
    int or None
        The index just past the substitution, or ``None`` when none starts
        here.

    Examples
    --------
    >>> out: list[str] = []
    >>> _consume_substitution('$(echo hi)', 0, out)
    10
    >>> out
    [' echo hi']
    >>> _consume_substitution("plain", 0, out) is None
    True
    """
    character = line[start]
    if character == "$":
        return _consume_parens_substitution(line, start, out)
    if character == "`":
        return _consume_backtick_substitution(line, start, out)
    return None


def _consume_parens_substitution(line: str, start: int, out: list[str]) -> int | None:
    """Append a ``$(...)`` substitution to *out*, and return its end.

    Parameters
    ----------
    line : str
        The whole line.
    start : int
        Where the ``$`` sits.
    out : list of str
        The executable text accumulated so far for the line.

    Returns
    -------
    int or None
        The index just past the ``)``, or ``None`` when this ``$`` opens none.
    """
    if line[start + 1 : start + 2] != "(":
        return None
    closing = line.find(")", start + 2)
    inner = line[start + 2 :] if closing < 0 else line[start + 2 : closing]
    out.append(" " + _executable_text_of_line(inner))
    return closing + 1 if closing >= 0 else len(line)


def _consume_backtick_substitution(line: str, start: int, out: list[str]) -> int | None:
    """Append a backtick substitution to *out*, and return its end.

    Parameters
    ----------
    line : str
        The whole line.
    start : int
        Where the opening backtick sits.
    out : list of str
        The executable text accumulated so far for the line.

    Returns
    -------
    int or None
        The index just past the closing backtick, or ``None`` when there is
        none.
    """
    closing = line.find("`", start + 1)
    if closing < 0:
        return len(line)
    out.append(" " + _executable_text_of_line(line[start + 1 : closing]))
    return closing + 1


def runs_binstall(job: typ.Mapping[str, object]) -> bool:
    """Report whether any step executes ``cargo binstall``.

    Parameters
    ----------
    job : Mapping
        One parsed job.

    Returns
    -------
    bool
        Whether the job invokes the tool an install would provide.

    Examples
    --------
    >>> runs_binstall({"steps": [{"run": "cargo binstall -y cargo-x"}]})
    True
    >>> runs_binstall({"steps": [{"run": "cargo test"}]})
    False
    >>> runs_binstall({"steps": [{"run": "echo 'cargo binstall -y cargo-x'"}]})
    False
    """
    return any(
        BINSTALL_INVOCATION.search(executable_text(script)) is not None
        for step in steps(job)
        if isinstance(script := step.get("run"), str)
    )


def disables_binstall(step: typ.Mapping[str, object]) -> bool:
    """Report whether a setup step turns the cargo-binstall install off.

    YAML may spell the value as a string or a boolean, so it is compared
    after normalisation rather than to one spelling.

    Parameters
    ----------
    step : Mapping
        One ``setup-rust`` step.

    Returns
    -------
    bool
        Whether the step passes ``install-binstall: 'false'``.

    Examples
    --------
    >>> disables_binstall({"with": {"install-binstall": "false"}})
    True
    >>> disables_binstall({"with": {"install-binstall": False}})
    True
    >>> disables_binstall({"with": {"install-mold": "true"}})
    False
    """
    settings = step.get("with")
    if not isinstance(settings, dict):
        return False
    value = settings.get(BINSTALL_INPUT)
    if value is None:
        return False
    return str(value).strip().lower() == "false"


def violations(
    workflow: str, job_name: str, job: typ.Mapping[str, object]
) -> list[str]:
    """Return the ways one job's install disagrees with its own use.

    Parameters
    ----------
    workflow : str
        The workflow file's name, for the report.
    job_name : str
        The job identifier, for the report.
    job : Mapping
        The parsed job.

    Returns
    -------
    list of str
        One line per disagreeing ``setup-rust`` step, empty when the job
        either installs the tool it runs or disables the one it does not.

    Examples
    --------
    >>> violations("ci.yml", "lint", {"steps": [{"uses": SETUP_RUST + "abc"}]})
    ['ci.yml:lint installs cargo-binstall and no step runs it']
    >>> violations("release.yml", "publish", {"steps": [
    ...     {"uses": SETUP_RUST + "abc", "with": {"install-binstall": "false"}},
    ...     {"run": "cargo binstall -y cargo-x"},
    ... ]})
    ['release.yml:publish disables cargo-binstall but runs it']
    """
    needed = runs_binstall(job)
    problems = []
    for step in setup_steps(job):
        disabled = disables_binstall(step)
        if needed and disabled:
            problems.append(f"{workflow}:{job_name} disables cargo-binstall but runs it")
        if not needed and not disabled:
            problems.append(
                f"{workflow}:{job_name} installs cargo-binstall and no step runs it"
            )
    return problems


def test_every_setup_rust_step_matches_its_job_s_need() -> None:
    """No job in any workflow disagrees with its own use of the tool.

    The counters keep the check non-vacuous in both directions: a reader
    that found no disabled install pins nothing, and one that found no
    consumer cannot show the rule spares the job that needs it.
    """
    problems: list[str] = []
    disabled = 0
    consumers = 0
    for name, document in read_workflows(WORKFLOWS).items():
        for job_name, job in workflow_jobs(document).items():
            installs = setup_steps(job)
            if not installs:
                continue
            problems.extend(violations(name, job_name, job))
            disabled += sum(disables_binstall(step) for step in installs)
            consumers += int(runs_binstall(job))
    assert problems == [], "setup-rust installs disagree with their jobs: " + "; ".join(
        problems
    )
    assert disabled > 0, "no job disables the unused cargo-binstall install"
    assert consumers > 0, "no job runs cargo binstall, so the exemption is untested"


def test_a_job_that_runs_the_tool_may_install_it() -> None:
    """The release dry run's shape is accepted in the direction it needs."""
    job = {
        "steps": [
            {"uses": SETUP_RUST + "abc", "with": {"install-binstall": "true"}},
            {"run": "cargo binstall -y cargo-x"},
        ]
    }
    assert violations("release.yml", "verify", job) == [], (
        "a job that runs cargo binstall must be allowed to install it"
    )
    assert violations(
        "release.yml",
        "verify",
        {"steps": [{"uses": SETUP_RUST + "abc"}, {"run": "cargo binstall -y x"}]},
    ) == [], "the action's default is enabled, so omitting the input is compliant"


def test_a_comment_or_printed_text_is_not_a_consumer() -> None:
    """Only executable text counts as running the tool.

    A workflow that removed its last invocation but kept a comment or an
    ``echo`` of the command still installs nothing it uses. Counting either
    would let the install pass the contract unexercised.
    """
    for script in (
        "# cargo binstall -y cargo-x",
        "echo 'cargo binstall -y cargo-x'",
        'echo "cargo binstall -y cargo-x"',
        "cargo test  # cargo binstall -y cargo-x",
    ):
        job = {"steps": [{"uses": SETUP_RUST + "abc"}, {"run": script}]}
        assert not runs_binstall(job), f"{script!r} must not count as a consumer"
        assert violations("ci.yml", "lint", job), (
            f"the unused install must still be reported when {script!r} is present"
        )


def test_a_command_substitution_is_a_consumer() -> None:
    """The shell runs a substitution, so the tool is a consumer there.

    `result="$(cargo binstall -y cargo-x)"` assigns the command's output,
    and stripping the double-quoted span wholesale would hide it: a job that
    disables the install would then pass the contract while running the
    tool. The substitution survives the scan, and the job is a consumer.
    """
    for script in (
        'result="$(cargo binstall -y cargo-x)"',
        "result=`cargo binstall -y cargo-x`",
        'echo "$(cargo binstall -y cargo-x)"',
    ):
        job = {"steps": [{"uses": SETUP_RUST + "abc", "with": {"install-binstall": "false"}}, {"run": script}]}
        assert runs_binstall(job), f"{script!r} runs the tool"
        assert violations("ci.yml", "lint", job), (
            f"a disabled install over a consumer must be reported: {script!r}"
        )


def test_a_hash_inside_a_word_does_not_start_a_comment() -> None:
    """A parameter expansion is not a comment, and hides nothing after it.

    Bash starts a comment only at a word boundary, so `${name#pre}` is part
    of the command and the `cargo binstall` after the `;` still runs. Cutting
    the line at the first `#` would hide that consumer.
    """
    script = "name=prefix; printf '%s' ${name#pre}; cargo binstall -y cargo-x"
    job = {"steps": [{"uses": SETUP_RUST + "abc", "with": {"install-binstall": "false"}}, {"run": script}]}
    assert runs_binstall(job), "a `#` inside a word is not a comment"
    assert violations("ci.yml", "lint", job), "the consumer after the expansion must be reported"


def test_a_job_without_the_action_is_silent() -> None:
    """The rule judges the install, not the tool's absence."""
    job = {"steps": [{"run": "make test"}]}
    assert violations("ci.yml", "test", job) == [], (
        "a job that neither installs nor runs the tool is compliant"
    )
    assert violations("ci.yml", "test", {"steps": []}) == [], (
        "a job with no steps is compliant"
    )
