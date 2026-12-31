"""Contract for verifying workspace archives in one Cargo run.

``make package-workspace`` is the pull-request packaging gate. Between
releases a `cargo package` verification resolves a crate's siblings from the
registry at the requirement version, and the published sibling lacks API the
workspace has since gained (#414, #761). Staging every publishable member in
one Cargo invocation instead builds each packaged crate against its packaged
siblings, from a fresh temporary target directory.

Both halves are pinned here: the CI step that runs it on every pull request
and both platforms, and the Make target behind that step. Naming only one
would let the other move out from under the gate.

The behavioural tests that run the real target against the isolated workspace
in ``tests/fixtures/package_workspace`` live beside this module in
``package_workspace_behaviour_test.py``; they share helpers from
``package_workspace_support.py``.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import shlex
import typing as typ
from pathlib import Path

import tomllib
from makefile_support import recipe_lines
from package_workspace_support import FIXTURE_WORKSPACE, VERIFY_TARGET
from workflow_reading import read_workflows, workflow_jobs

REPOSITORY_ROOT: typ.Final[Path] = Path(__file__).resolve().parents[2]
WORKFLOWS: typ.Final[Path] = REPOSITORY_ROOT / ".github" / "workflows"
MAKEFILE_PATH: typ.Final[Path] = REPOSITORY_ROOT / "Makefile"
LADING_PATH: typ.Final[Path] = REPOSITORY_ROOT / "lading.toml"

#: The job and step that run the pull-request verification.
BUILD_TEST_JOB: typ.Final[str] = "build-test"
VERIFY_STEP: typ.Final[str] = "Verify workspace packages"

#: The registry the packaging names explicitly. `ortho_config_test_helpers`
#: restricts its publishable registries, so the invocation must name one
#: every sibling's manifest accepts.
PACKAGING_REGISTRY: typ.Final[str] = "crates-io"

#: Flags that would defeat the verification if they appeared.
DEFEAT_FLAGS: typ.Final[frozenset[str]] = frozenset(
    {"--no-verify", "--list", "-l"}
)


def _build_test_job() -> dict[str, object]:
    """Return the parsed ``build-test`` job from the read workflows."""
    jobs = {
        name: job
        for document in read_workflows(WORKFLOWS).values()
        for name, job in workflow_jobs(document).items()
    }
    job = jobs.get(BUILD_TEST_JOB)
    assert isinstance(job, dict), f"no workflow declares a {BUILD_TEST_JOB!r} job"
    return job


def _verify_step() -> dict[str, object]:
    """Return the single ``Verify workspace packages`` step."""
    raw_steps = _build_test_job().get("steps")
    steps: list[object] = raw_steps if isinstance(raw_steps, list) else []
    matches = [
        step
        for step in steps
        if isinstance(step, dict) and step.get("name") == VERIFY_STEP
    ]
    assert len(matches) == 1, (
        f"expected one {VERIFY_STEP!r} step in {BUILD_TEST_JOB!r}, found "
        f"{len(matches)}"
    )
    return matches[0]


def _package_command() -> list[str]:
    """Return the ``cargo package`` tokens from the verified recipe.

    The recipe joins its lines with backslash continuations and indents the
    wrapped lines, so both are normalised before tokenising.
    """
    makefile = MAKEFILE_PATH.read_text(encoding="utf-8")
    recipe = " ".join(recipe_lines(makefile, VERIFY_TARGET))
    assert recipe, f"the Makefile defines no {VERIFY_TARGET!r} recipe"
    return shlex.split(recipe.replace("\\", " "))


def test_the_step_runs_on_every_platform_and_pull_request() -> None:
    """Each leg of ``build-test`` verifies packages, unconditionally.

    A condition on the step would let a pull request, or the Windows leg,
    skip the verification that this contract exists to guarantee.
    """
    step = _verify_step()
    assert "if" not in step, (
        f"the {VERIFY_STEP!r} step is conditional: {step.get('if')!r}"
    )
    assert step.get("run") == f"make {VERIFY_TARGET}", (
        f"the {VERIFY_STEP!r} step runs {step.get('run')!r}, not make "
        f"{VERIFY_TARGET!r}"
    )


def test_the_target_packages_the_publish_order_without_verifying_shortcuts() -> None:
    """The target packages every publishable member, as one Cargo run.

    Selecting fewer crates would verify a subset; ``--no-verify`` or a
    listing flag would produce archives without building them.
    """
    tokens = _package_command()
    cargo_index = tokens.index("$(CARGO)")
    package_index = tokens.index("package", cargo_index)
    tail = tokens[package_index:]
    assert package_index == cargo_index + 1, (
        f"$(CARGO) is not immediately followed by `package`: {tokens}"
    )
    assert not (set(tail) & DEFEAT_FLAGS), (
        f"the recipe passes a flag that defeats verification: {tokens}"
    )
    assert tail[tail.index("--registry") + 1] == PACKAGING_REGISTRY, (
        f"the recipe does not name the {PACKAGING_REGISTRY!r} registry: {tokens}"
    )
    assert "--locked" in tail, f"the recipe does not pass --locked: {tokens}"
    order = tomllib.loads(LADING_PATH.read_text(encoding="utf-8"))["publish"]["order"]
    selected = [tail[i + 1] for i, token in enumerate(tail) if token == "-p"]
    assert selected == order, (
        f"the target packages {selected}, not the lading publish order {order}"
    )


def test_the_target_uses_a_fresh_temporary_target_directory() -> None:
    """A reused target directory can mask a changed export.

    A sibling that keeps the same version makes a stale staged archive look
    current, so each run needs its own directory, removed on exit.
    """
    makefile = MAKEFILE_PATH.read_text(encoding="utf-8")
    recipe = " ".join(recipe_lines(makefile, VERIFY_TARGET))
    assert "mktemp -d" in recipe, "the target does not create a fresh staging directory"
    assert "trap" in recipe and "rm -rf" in recipe, (
        "the target does not remove its staging directory on exit"
    )
    assert '--target-dir "$$staging"' in recipe, (
        "the packaging does not use the temporary staging directory"
    )


#: Stands in for Cargo in the staging tests. It records whether the
#: ``--target-dir`` directory already exists when the target invokes it, so a
#: test can tell the staging directory was created before the call and removed
#: after it, without running a build.
STAND_IN_CARGO: typ.Final[str] = """#!/bin/sh
previous=
target=
for argument in "$@"; do
    if [ "$previous" = "--target-dir" ]; then
        target=$argument
    fi
    previous=$argument
done
state=missing
if [ -n "$target" ] && [ -d "$target" ]; then
    state=present
fi
printf '%s %s\\n' "$state" "$target" >> "$CARGO_INVOCATIONS"
exit 0
"""


def test_the_fixture_workspace_mirrors_the_publish_order() -> None:
    """The fixture must name the crates the target selects.

    The target passes one ``-p`` per publishable member. A fixture that drifts
    from the publish order would fail packaging for the wrong reason.
    """
    order = tomllib.loads(LADING_PATH.read_text(encoding="utf-8"))["publish"]["order"]
    manifest = tomllib.loads(
        (FIXTURE_WORKSPACE / "Cargo.toml").read_text(encoding="utf-8")
    )
    assert manifest["workspace"]["members"] == order, (
        f"the fixture members {manifest['workspace']['members']} do not match "
        f"the publish order {order}"
    )
