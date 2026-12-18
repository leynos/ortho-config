"""Behaviour of the Windows complexity self-test.

``scripts/verify_windows_complexity_gate.py`` is the evidence that the
Windows-target complexity gate still fails when it should. A real run only
ever takes the happy path, because the probe is built to produce exactly the
output the verifier wants. Each refusal matters, though: a verifier that
accepted a build which merely warned would report a gate that does not gate.

The probe is injected through the ``probe`` parameter with crafted outputs,
one per refusal, so each branch is reached and its message asserted. The real
probe is exercised by CI through ``make check-windows-complexity-gate``.
"""

from __future__ import annotations

import pathlib
import subprocess
import sys
import typing as typ

import pytest

SCRIPT_DIRECTORY = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPT_DIRECTORY) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIRECTORY))

# The script directory is not a package, so the import follows the path
# insertion above; E402 is expected here and nowhere else.
from verify_windows_complexity_gate import (  # noqa: E402
    GateVerificationError,
    accept_in_limit,
    configured_limit,
    read_configuration,
    reject_over_limit,
    verify,
)

#: The limit the workspace configures, which the fakes echo.
LIMIT = 9

#: A diagnostic shaped like the lint's, naming the probe's over-limit example.
OVER_LIMIT_DIAGNOSTIC = (
    "error: `over_limit` has a cognitive complexity of 11 (limit 9).\n"
    "error: could not compile `windows_complexity_probe` (lib) due to 1 error.\n"
)

#: The configuration text the fake runs score against.
CONFIGURATION = (
    "[whitaker]\nexperimental = []\n\n"
    "[macro_aware_cognitive_complexity]\nmax_complexity = 9\n"
)


def finished(returncode: int, output: str = "") -> subprocess.CompletedProcess[str]:
    """Return a finished probe shaped like the gate's boundary.

    Parameters
    ----------
    returncode : int
        The exit status the fake reports.
    output : str
        Everything the fake wrote; the gate writes its diagnostics to standard
        error, and the verifier reads both streams together.

    Returns
    -------
    subprocess.CompletedProcess
        The record, with *output* on standard error.
    """
    return subprocess.CompletedProcess([], returncode, "", output)


#: A scripted probe and the directions it recorded: callers pass the finished
#: processes the next probe runs should return and receive the probe to inject
#: plus the list it records directions in.
ScriptedProbe = typ.Callable[
    ...,
    tuple[
        typ.Callable[..., subprocess.CompletedProcess[str]],
        list[bool],
    ],
]


@pytest.fixture()
def gate() -> ScriptedProbe:
    """Script the probe runs and record which direction each one asked for.

    Returns
    -------
    callable
        A function taking a finished process, and returning the probe to
        inject and the list of `over_limit` flags it records.
    """
    results: list[subprocess.CompletedProcess[str]] = []
    calls: list[bool] = []

    def fake_probe(
        *, whitaker: str, target: str, over_limit: bool
    ) -> subprocess.CompletedProcess[str]:
        """Return the next scripted result and record the direction asked for.

        Parameters
        ----------
        whitaker : str
            The launcher, unused.
        target : str
            The triple, unused.
        over_limit : bool
            Whether the over-limit feature was requested.

        Returns
        -------
        subprocess.CompletedProcess
            The next scripted result.
        """
        calls.append(over_limit)
        if not results:
            raise AssertionError("the test scripted too few gate runs")
        return results.pop(0)

    def script(
        *items: subprocess.CompletedProcess[str],
    ) -> tuple[
        typ.Callable[..., subprocess.CompletedProcess[str]], list[bool]
    ]:
        """Queue the results and return the probe with the recorded calls.

        Parameters
        ----------
        *items : subprocess.CompletedProcess
            The results the next probe runs should return, in call order.

        Returns
        -------
        tuple
            The probe callable and the directions recorded so far.
        """
        results.extend(items)
        return fake_probe, calls

    return script


def test_the_in_limit_build_must_pass(
    gate: ScriptedProbe,
) -> None:
    """A non-zero in-limit build is a gate failure, not a warning.

    The in-limit example proves the gate is not rejecting everything; if it
    does not build, the probe proves nothing.
    """
    probe, _ = gate(finished(1, "error: something else\n"))
    with pytest.raises(GateVerificationError, match="in-limit example did not pass"):
        accept_in_limit(whitaker="w", target="t", probe=probe)


def test_a_passing_in_limit_build_is_accepted(
    gate: ScriptedProbe,
) -> None:
    """The passing direction returns quietly and asks for the default build."""
    probe, calls = gate(finished(0))
    accept_in_limit(whitaker="w", target="t", probe=probe)
    assert calls == [False], f"the in-limit run enables no feature: {calls}"


def test_the_over_limit_build_must_be_reported(
    gate: ScriptedProbe,
) -> None:
    """A zero exit means the gate let an over-limit function through."""
    probe, _ = gate(finished(0))
    with pytest.raises(GateVerificationError, match="over-limit example passed"):
        reject_over_limit(whitaker="w", target="t", limit=LIMIT, probe=probe)


def test_a_failure_without_a_diagnostic_is_rejected(
    gate: ScriptedProbe,
) -> None:
    """A build that failed for another reason has not demonstrated the gate."""
    probe, _ = gate(finished(1, "error: could not compile `windows_complexity_probe`\n"))
    with pytest.raises(GateVerificationError, match="without a complexity diagnostic"):
        reject_over_limit(whitaker="w", target="t", limit=LIMIT, probe=probe)


def test_a_score_within_the_stated_limit_is_rejected(
    gate: ScriptedProbe,
) -> None:
    """A diagnostic whose score is within its own limit proves nothing.

    This is the shape a description-only edit to the lint would produce: it
    reports, but nothing exceeded anything.
    """
    probe, _ = gate(
        finished(1, "error: `over_limit` has a cognitive complexity of 9 (limit 9).\n")
    )
    with pytest.raises(GateVerificationError, match="within the stated limit"):
        reject_over_limit(whitaker="w", target="t", limit=LIMIT, probe=probe)


def test_a_stated_limit_that_differs_from_the_configuration_is_rejected(
    gate: ScriptedProbe,
) -> None:
    """The gate must score at the repository's threshold, not its own.

    A run whose stated limit disagrees with `dylint.toml` is grading a
    different contract from the one the workspace declares.
    """
    probe, _ = gate(
        finished(1, "error: `over_limit` has a cognitive complexity of 13 (limit 12).\n")
    )
    with pytest.raises(GateVerificationError, match="dylint.toml sets"):
        reject_over_limit(whitaker="w", target="t", limit=LIMIT, probe=probe)


@pytest.mark.parametrize(
    ("output", "expected"),
    [
        (
            "error: `other` has a cognitive complexity of 11 (limit 9).\n",
            "names no 'over_limit'",
        ),
        (
            OVER_LIMIT_DIAGNOSTIC
            + "error: `in_limit` has a cognitive complexity of 10 (limit 9).\n",
            "names the in-limit example",
        ),
    ],
    ids=["wrong-function", "in-limit-also-named"],
)
def test_a_diagnostic_that_names_the_wrong_example_is_rejected(
    gate: ScriptedProbe, output: str, expected: str
) -> None:
    """The reported function must be the over-limit example and nothing else.

    Naming another function means the probe is not isolating what it claims;
    naming the in-limit example too means the gate rejects the case it is
    supposed to accept.
    """
    probe, _ = gate(finished(1, output))
    with pytest.raises(GateVerificationError, match=expected):
        reject_over_limit(whitaker="w", target="t", limit=LIMIT, probe=probe)


def test_the_over_limit_score_is_returned(
    gate: ScriptedProbe,
) -> None:
    """The genuine diagnostic yields its score, which `verify` reports."""
    probe, calls = gate(finished(1, OVER_LIMIT_DIAGNOSTIC))
    scored = reject_over_limit(whitaker="w", target="t", limit=LIMIT, probe=probe)
    assert scored == 11, "the diagnostic's score must be returned"
    assert calls == [True], f"the over-limit run enables the feature: {calls}"


def test_verify_reports_both_directions(
    gate: ScriptedProbe,
) -> None:
    """The happy path names the evidence for each direction, at the shared limit."""
    probe, _ = gate(finished(0), finished(1, OVER_LIMIT_DIAGNOSTIC))
    lines = verify(whitaker="w", target="t", configuration=CONFIGURATION, probe=probe)
    assert lines == [
        f"in-limit example accepted at limit {LIMIT}",
        f"over-limit example reported at 11 (limit {LIMIT})",
    ], lines


def test_the_configured_limit_is_read_from_real_configuration_text() -> None:
    """A real `dylint.toml` body yields the threshold it sets."""
    assert configured_limit(CONFIGURATION) == 9, "the configured limit must be read"


def test_several_configured_limits_are_rejected() -> None:
    """Two different `max_complexity` values make the threshold ambiguous.

    Reading either one would score the probe at a limit the workspace does not
    have, so the ambiguity is a failure rather than a guess.
    """
    text = "max_complexity = 9\nmax_complexity = 11\n"
    with pytest.raises(GateVerificationError, match="several max_complexity"):
        configured_limit(text)


def test_a_missing_configuration_file_is_a_gate_error(tmp_path: pathlib.Path) -> None:
    """A missing `dylint.toml` becomes a verification failure at the boundary.

    An uncaught `FileNotFoundError` would read as a script crash rather than a
    gate that could not be scored, and the message has to name the file.
    """
    missing = tmp_path / "absent-whitaker-config.toml"
    with pytest.raises(GateVerificationError, match="cannot read"):
        read_configuration(missing)


def test_an_unreadable_configuration_path_is_a_gate_error(
    tmp_path: pathlib.Path,
) -> None:
    """A path that is not a readable file also becomes a gate error.

    A directory fails differently across platforms, so asserting the conversion
    rather than one exception type keeps the contract portable.
    """
    with pytest.raises(GateVerificationError, match="cannot read"):
        read_configuration(tmp_path)


def test_read_configuration_reads_the_repository_file() -> None:
    """The default path resolves to the repository's real configuration."""
    text = read_configuration()
    assert configured_limit(text) == LIMIT, (
        "the real dylint.toml must set the workspace threshold"
    )
