"""Read the sccache wiring out of the Rust workflows.

sccache needs two halves to do anything: a rustc wrapper, so the compiler
is actually invoked through it, and a backend, so the cache has somewhere
to live. Either half alone is worse than neither, because the job pays the
install and reports nothing amiss.

This module owns the policy constants and the readings that the contract in
``sccache_wiring_test.py`` asserts over. Three readings do the work:

- ``workflow_text`` is the single raw reader, over both workflow suffixes,
  and ``workflow_documents`` derives the parsed view from it so the two
  cannot disagree about which files are in scope.
- ``references_by_pin`` splits the shared-actions references into the pins
  governed by the one-SHA rule and the ones deliberately exempt from it.
  Pinning is asserted before the exemption, because the exemption is from
  the single-SHA rule and from nothing else.
- ``jobs_running_setup_rust`` discovers every job the shared Rust setup
  prepares, keyed by workflow and job so two documents may each declare a
  ``build``.

The contract itself stays in ``sccache_wiring_test.py``, which keeps every
collected test declaration and delegates its bodies to ``sccache_checks``.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import re
import typing as typ
from pathlib import Path

import yaml

WORKFLOWS: typ.Final[Path] = (
    Path(__file__).resolve().parents[2] / ".github" / "workflows"
)

#: The action whose presence marks a job as one the shared Rust setup
#: prepares, and therefore one where sccache is installed.
SETUP_RUST: typ.Final[str] = "leynos/shared-actions/.github/actions/setup-rust@"

#: Every reference into the shared-actions tree must move as one. A
#: partial repin leaves the repository unable to say which SHA it is on,
#: and the half left behind is the half that silently keeps the old
#: behaviour.
#:
#: Matched by repository prefix rather than by an enumerated list of
#: paths. A list is closed: a governed reference added later under a
#: path nobody thought to add would sit at any SHA it liked and this
#: contract would report agreement.
SHARED_ACTIONS_PREFIX: typ.Final[str] = "leynos/shared-actions/"

#: The references deliberately left at their own pin, each with the
#: reason. Named individually rather than allowed as a class, so adding
#: a third is a decision somebody has to write down.
#:
#: Keyed by the whole path inside the shared-actions tree and matched by
#: equality. A substring match would exempt every sibling whose path
#: merely begins with one of these: a later
#: ``.github/actions/rust-build-release-extra`` is a different action at
#: a pin of its own, and skipping it would drop its SHA from the set the
#: one-SHA assertion reads, so a partial repin would report agreement.
PINNED_SEPARATELY: typ.Final[dict[str, str]] = {
    ".github/actions/rust-build-release": (
        "serves the release build, which the action excludes from sccache"
    ),
    ".github/workflows/mutation-cargo.yml": (
        "a reusable workflow, which caller job env cannot reach"
    ),
    ".github/workflows/delayed-pr-comment.yml": (
        "a reusable workflow that sleeps and compiles nothing, so it moves "
        "with its own fixes rather than with the Rust setup pin"
    ),
    ".github/actions/report-scheduled-failure": (
        "opens an issue and compiles nothing, so it moves with its own fixes"
    ),
}

#: Pins known to install sccache while exporting neither half. Reverting
#: to one of these is the regression this contract exists to catch, and
#: naming them is cheaper and more honest than fetching the action's text
#: over the network from a test that must run offline.
PINS_WITHOUT_THE_WRAPPER: typ.Final[frozenset[str]] = frozenset(
    {
        "32c8ea649ea44d40119f348ad48861212532061f",
    }
)

#: Jobs that run the shared Rust setup and are nevertheless allowed no
#: backend, each with the reason it compiles nothing worth caching.
#:
#: `verify-published-assets` is not excluded because of the event. This
#: workflow triggers on a tag push and on workflow_dispatch, never on
#: `release`, so the action's own `github.event_name != 'release'` guard
#: does not reach it. It is excluded because it dry-runs `cargo binstall`
#: against already published archives and builds nothing.
#: Keyed by workflow and job, the same identity the discovery uses. A
#: job identifier is unique only within its own document, so an
#: exclusion keyed on the name alone would excuse a same-named job in
#: any other workflow, which is the opposite of naming exclusions
#: individually.
NO_BACKEND_EXPECTED: typ.Final[dict[tuple[str, str], str]] = {
    ("release.yml", "verify-published-assets"): (
        "dry-runs cargo binstall against published archives"
    ),
    ("prover-tools.yml", "production-proofs"): (
        "runs Verus, whose compiler driver sccache cannot cache"
    ),
}

SHA = re.compile(r"@([0-9a-f]{40})\b")

#: The developers' guide, which states the pin in prose beside the
#: contract that holds it.
GUIDE: typ.Final[Path] = (
    Path(__file__).resolve().parents[2] / "docs" / "developers-guide.md"
)

#: Any commit-looking token in that prose. Eight is the shortest
#: abbreviation this repository writes.
GUIDE_SHA = re.compile(r"\b[0-9a-f]{8,40}\b")

#: The lengths this repository writes a commit at: an eight-character
#: abbreviation, or the whole forty.
PIN_LENGTHS: typ.Final[frozenset[int]] = frozenset({8, 40})


def is_commit_like(token: str) -> bool:
    """Return whether a token in the guide's prose could be a commit.

    An all-decimal token of some other length is a GitHub Actions run
    identifier, not a commit. The guide cites five of them beside its
    timeout measurements, and they are eleven digits, which is inside
    `GUIDE_SHA`'s range and made entirely of characters `[0-9a-f]`
    accepts. Sweeping them as stale pins reported five commits that do
    not exist.

    The discrimination is by length rather than by "contains a letter",
    and the difference matters in the direction that would hurt. An
    eight-character abbreviation of a real commit is all decimal digits
    about one time in forty-three, so a letter test would quietly stop
    sweeping those, which is the class of pin this contract exists to
    catch. A run identifier is never eight or forty digits long.

    Parameters
    ----------
    token : str
        A token `GUIDE_SHA` matched.

    Returns
    -------
    bool
        True when the token is a length this repository writes a commit
        at, or carries a hex letter and so cannot be a decimal
        identifier.
    """
    return len(token) in PIN_LENGTHS or not token.isdigit()

#: A same-tree reference, split into the path inside the shared-actions
#: tree and whatever follows the ``@``. The reference is read as a whole
#: rather than scanned for a SHA, so the path can be compared exactly and
#: an unpinned ``@v1`` still reaches the assertion below.
REFERENCE = re.compile(
    re.escape("leynos/shared-actions/") + r"(?P<path>[^@\s'\"]+)@(?P<ref>[^\s'\"]+)"
)


def workflow_text() -> dict[str, str]:
    """Read every workflow document as text.

    Returns
    -------
    dict[str, str]
        File name to raw text. The single reader; the parsed view below
        is derived from it so the two cannot disagree about which files
        are in scope.
    """
    # Both suffixes. GitHub runs a workflow named either way, so a sweep
    # over one of them reports repository-wide coverage while ignoring
    # half the places a Rust job can be declared.
    return {
        path.name: path.read_text(encoding="utf-8")
        for pattern in ("*.yml", "*.yaml")
        for path in sorted(WORKFLOWS.glob(pattern))
    }


def workflow_documents() -> dict[str, dict[str, typ.Any]]:
    """Parse every workflow document.

    Returns
    -------
    dict[str, dict]
        File name to parsed document.
    """
    return {name: yaml.safe_load(text) for name, text in workflow_text().items()}


def pinned_shas() -> dict[str, set[str]]:
    """Map each SHA a same-tree reference names to the files naming it.

    Returns
    -------
    dict[str, set[str]]
        Commit SHA to the workflow file names that pin it.

    Raises
    ------
    AssertionError
        If a reference is not pinned to a 40-hex commit SHA.
    """
    found, _ = references_by_pin()
    return found


def exempt_shas() -> frozenset[str]:
    """Return the commits the separately pinned references sit at.

    The exemption in `PINNED_SEPARATELY` is from the single-SHA rule,
    and those references may therefore sit at a commit of their own. The
    guide is entitled to record which, so the guide sweep has to treat
    those commits as answers rather than as stale pins; without this it
    would report a correctly documented exempt revision as a pin nothing
    uses.

    Returns
    -------
    frozenset of str
        Every commit an exempt reference names. Read from the workflows
        rather than listed, so a repin of one of them needs no edit
        here.
    """
    _, exempt = references_by_pin()
    return exempt


def references_by_pin() -> tuple[dict[str, set[str]], frozenset[str]]:
    """Return the same-tree pins and the separately pinned ones apart.

    Returns
    -------
    tuple
        The mapping every caller of `pinned_shas` wants, and the set of
        commits the exempt references name.

    Raises
    ------
    AssertionError
        If a reference is not pinned to a 40-hex commit SHA.
    """
    found: dict[str, set[str]] = {}
    exempt: set[str] = set()
    for name, text in workflow_text().items():
        for line in text.splitlines():
            if SHARED_ACTIONS_PREFIX not in line:
                continue
            reference = REFERENCE.search(line)
            assert reference is not None, (
                f"{name}: a {SHARED_ACTIONS_PREFIX} reference could not be "
                f"read as a path and a ref: {line.strip()}"
            )
            # Pinning is asserted before the exemption, not after. The
            # exemption is from the single-SHA rule, and only from that:
            # these two references may sit at a commit of their own, not
            # at a mutable ref. Skipping first let `rust-build-release@main`
            # past every assertion here, which is the reference most worth
            # holding to a commit, since it builds what gets published.
            assert SHA.fullmatch("@" + reference.group("ref")) is not None, (
                f"{name}: a {SHARED_ACTIONS_PREFIX} reference is not pinned "
                f"to a 40-hex commit SHA: {line.strip()}"
            )
            if reference.group("path") in PINNED_SEPARATELY:
                exempt.add(reference.group("ref"))
                continue
            found.setdefault(reference.group("ref"), set()).add(name)
    return found, frozenset(exempt)


def jobs_running_setup_rust() -> dict[tuple[str, str], dict[str, typ.Any]]:
    """Find every job with a shared Rust setup step.

    Keyed by workflow and job rather than by job alone. A job identifier
    is unique only within its own document, so two workflows may each
    declare a `build`, and a reading keyed on the name keeps whichever
    it saw last. The jobs here have distinct identifiers today; the
    point of discovering them rather than listing them is the job added
    later, and that is exactly the one a name collision would drop.
    Losing it is silent: the parametrised assertions below simply report
    on one job instead of two.

    Returns
    -------
    dict[tuple[str, str], dict]
        Workflow file name and job identifier, to the job's mapping.
    """
    found: dict[tuple[str, str], dict[str, typ.Any]] = {}
    for workflow, document in workflow_documents().items():
        for name, job in (document.get("jobs") or {}).items():
            steps = job.get("steps") or []
            if any(str(step.get("uses", "")).startswith(SETUP_RUST) for step in steps):
                found[workflow, name] = job
    return found


#: The exact statistics invocation. Asserted by value rather than by
#: the presence of `SCCACHE_PATH`, because a substring check accepts
#: `${SCCACHE_PATH:-sccache}`, which defaults back to the bare name this
#: contract exists to keep out.
STATISTICS_INVOCATION: typ.Final[str] = '"${SCCACHE_PATH}" --show-stats'
