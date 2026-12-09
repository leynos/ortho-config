"""Contract for the Markdown formatting recipes and their version pin.

``make fmt`` once shelled out to an undeclared ``mdformat-all`` wrapper, so a
contributor with a different ``mdtablefix`` release reformatted committed
documents that CI never checked. The recipes now call ``mdtablefix`` directly
and refuse any release other than the one named by
``tools/mdtablefix/VERSION``, which is also the version input of CI's
``Install mdtablefix`` step.

The contract drives the real recipes with recording stand-ins for Cargo,
``mdtablefix`` and ``markdownlint-cli2``. That is the boundary the recipes own:
the assertions are about the command each recipe builds, its order, and where
it stops, not about what the formatters themselves do. The CI reading checks
the repository end of the pin; it does not repeat the platform placement rules
``runner_placement_test.py`` already owns.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import os
import pathlib
import re
import subprocess  # noqa: S404 - the contract runs the real Make recipes.
import typing as typ

import pytest
from prover_tools_fakes import (
    REPOSITORY_ROOT,
    read_records,
    run_make,
    write_executable,
)
from workflow_reading import read_workflows, workflow_jobs

MAKEFILE: typ.Final[pathlib.Path] = REPOSITORY_ROOT / "Makefile"
VERSION_FILE: typ.Final[pathlib.Path] = (
    REPOSITORY_ROOT / "tools" / "mdtablefix" / "VERSION"
)
WORKFLOWS: typ.Final[pathlib.Path] = REPOSITORY_ROOT / ".github" / "workflows"

SELECT: typ.Final[tuple[str, ...]] = ("--git", "--include-untracked")
RULES: typ.Final[tuple[str, ...]] = (
    "--wrap",
    "--renumber",
    "--breaks",
    "--ellipsis",
    "--fences",
)

INSTALL_STEP: typ.Final[str] = "Install mdtablefix"
LINUX_ONLY: typ.Final[str] = "${{ matrix.platform == 'linux' }}"
ACTION_PIN: typ.Final[re.Pattern[str]] = re.compile(
    r"leynos/shared-actions/\.github/actions/install-mdtablefix@[0-9a-f]{40}"
)


def _pinned_version() -> str:
    """Return the release named by ``tools/mdtablefix/VERSION``."""
    return VERSION_FILE.read_text(encoding="utf-8").strip()


def _fake_tool_source(capture: pathlib.Path) -> str:
    """Return one recording script that behaves as the tool it is named for.

    Each stand-in records its argv as a JSON line, prints a version when asked
    for ``--version``, and can be made to fail through the environment. The
    script is written under three names; ``Path(sys.argv[0]).name`` is what
    selects the behaviour, so the Makefile sees the executable it was given.
    """
    return f"""
    #!/usr/bin/env python3
    import json
    import os
    import sys
    from pathlib import Path

    name = Path(sys.argv[0]).name
    args = sys.argv[1:]
    with Path({str(capture)!r}).open("a", encoding="utf-8") as output:
        output.write(json.dumps({{"path": sys.argv[0], "args": args}}) + "\\n")

    if name == "mdtablefix" and "--version" in args:
        print(os.environ.get("MDTABLEFIX_VERSION_OUTPUT", "mdtablefix 0.0.0"))
    elif name == "cargo" and os.environ.get("FAIL_CARGO") == "1":
        raise SystemExit("cargo rejected the request")
    elif (
        name == "mdtablefix"
        and "--version" not in args
        and os.environ.get("FAIL_MDTABLEFIX_FORMAT") == "1"
    ):
        raise SystemExit("mdtablefix rejected the request")
    elif name == "markdownlint-cli2" and os.environ.get("FAIL_MDLINT") == "1":
        raise SystemExit("markdownlint rejected the request")
    """


class FakeTools(typ.NamedTuple):
    """Recording stand-ins and the environment that reaches them."""

    env: dict[str, str]
    capture: pathlib.Path
    cargo: pathlib.Path
    mdtablefix: pathlib.Path
    mdlint: pathlib.Path


@pytest.fixture
def tools(tmp_path: pathlib.Path) -> FakeTools:
    """Create the stand-in tool chain for one contract case."""
    capture = tmp_path / "tool-calls.jsonl"
    source = _fake_tool_source(capture)
    bin_dir = tmp_path / "bin"
    cargo = write_executable(bin_dir / "cargo", source)
    mdtablefix = write_executable(bin_dir / "mdtablefix", source)
    mdlint = write_executable(bin_dir / "markdownlint-cli2", source)
    env = os.environ.copy()
    env["MDTABLEFIX_VERSION_OUTPUT"] = f"mdtablefix {_pinned_version()}"
    return FakeTools(
        env=env,
        capture=capture,
        cargo=cargo,
        mdtablefix=mdtablefix,
        mdlint=mdlint,
    )


def _call(path: pathlib.Path, *args: str) -> dict[str, object]:
    """Return the record a stand-in writes for one invocation."""
    return {"path": str(path), "args": list(args)}


def _run(
    tools: FakeTools,
    target: str,
    *,
    mdtablefix: pathlib.Path | None = None,
    **environment: str,
) -> subprocess.CompletedProcess[str]:
    """Run one Make target against the stand-in tool chain."""
    variables = (
        f"CARGO={tools.cargo}",
        f"MDTABLEFIX={mdtablefix or tools.mdtablefix}",
        f"MDLINT={tools.mdlint}",
    )
    return run_make(target, env={**tools.env, **environment}, variables=variables)


def test_fmt_formats_cargo_then_the_pinned_formatter_then_the_linter(
    tools: FakeTools,
) -> None:
    """The version guard sits between Cargo and the formatter it vouches for."""
    result = _run(tools, "fmt")
    assert result.returncode == 0, f"make fmt failed: {result.stderr}"
    assert read_records(tools.capture) == [
        _call(tools.cargo, "fmt", "--all"),
        _call(tools.mdtablefix, "--version"),
        _call(tools.mdtablefix, "--in-place", *SELECT, *RULES),
        _call(tools.mdlint, "--fix", "**/*.md"),
    ]


def test_check_fmt_checks_cargo_then_the_pinned_formatter(tools: FakeTools) -> None:
    """The check recipe runs the same guard and changes no file."""
    result = _run(tools, "check-fmt")
    assert result.returncode == 0, f"make check-fmt failed: {result.stderr}"
    assert read_records(tools.capture) == [
        _call(tools.cargo, "fmt", "--all", "--", "--check"),
        _call(tools.mdtablefix, "--version"),
        _call(tools.mdtablefix, "--check", *SELECT, *RULES),
    ]


def test_both_recipes_pass_identical_selectors_and_rules(tools: FakeTools) -> None:
    """A selector or rule added to one recipe cannot leave the other behind."""
    fmt = _run(tools, "fmt")
    check = _run(tools, "check-fmt")
    assert fmt.returncode == 0 and check.returncode == 0, (
        f"a formatting recipe failed: {fmt.stderr} {check.stderr}"
    )
    formatting = [
        record
        for record in read_records(tools.capture)
        if record["path"] == str(tools.mdtablefix)
        and record["args"] != ["--version"]
    ]
    assert len(formatting) == 2, f"expected two formatting calls, found {formatting}"
    assert [record["args"][0] for record in formatting] == ["--in-place", "--check"]
    assert formatting[0]["args"][1:] == formatting[1]["args"][1:] == [*SELECT, *RULES]


def test_install_target_installs_the_pinned_release(tools: FakeTools) -> None:
    """The install target asks Cargo for the exact release the recipes accept."""
    result = _run(tools, "install-markdown-tools")
    assert result.returncode == 0, f"make install-markdown-tools failed: {result.stderr}"
    assert read_records(tools.capture) == [
        _call(
            tools.cargo,
            "install",
            "mdtablefix",
            "--version",
            _pinned_version(),
            "--locked",
        )
    ]


class StoppingPoint(typ.NamedTuple):
    """One stage at which a formatting recipe must stop.

    Attributes
    ----------
    target : str
        The Make target under test.
    environment : dict of str to str
        Environment overrides that make the stage fail.
    expected_calls : int
        How many tool calls happen before the recipe stops.
    guidance : str or None
        Text the failure must print, when it has a remedy to name.
    """

    target: str
    environment: dict[str, str]
    expected_calls: int
    guidance: str | None


#: Releases a substring or prefix match would wrongly accept. The guard compares
#: the whole field, so each of these must stop the recipe before formatting.
NEAR_MISS_VERSIONS: typ.Final[dict[str, str]] = {
    "prefix": "0.6.10",
    "suffix": "10.6.1",
    "prerelease": "0.6.1-rc1",
}


def _near_miss_version_cases() -> list[object]:
    """Return each near-miss release as a stopping point for both recipes."""
    return [
        pytest.param(
            StoppingPoint(
                target,
                {"MDTABLEFIX_VERSION_OUTPUT": f"mdtablefix {version}"},
                2,
                "make install-markdown-tools",
            ),
            id=f"{target.replace('-', '_')}_version_{label}",
        )
        for target in ("fmt", "check-fmt")
        for label, version in NEAR_MISS_VERSIONS.items()
    ]


#: Each stopping point, with a distinct identifier so none can be dropped by a
#: parameterization that shares one.
STOPPING_POINTS: typ.Final[list[object]] = [
    pytest.param(StoppingPoint("fmt", {"FAIL_CARGO": "1"}, 1, None), id="fmt_cargo"),
    pytest.param(
        StoppingPoint(
            "fmt",
            {"MDTABLEFIX_VERSION_OUTPUT": "mdtablefix 0.0.0"},
            2,
            "make install-markdown-tools",
        ),
        id="fmt_version",
    ),
    pytest.param(
        StoppingPoint("fmt", {"FAIL_MDTABLEFIX_FORMAT": "1"}, 3, None),
        id="fmt_formatter",
    ),
    pytest.param(
        StoppingPoint("fmt", {"FAIL_MDLINT": "1"}, 4, None),
        id="fmt_linter",
    ),
    pytest.param(
        StoppingPoint("check-fmt", {"FAIL_CARGO": "1"}, 1, None),
        id="check_cargo",
    ),
    pytest.param(
        StoppingPoint(
            "check-fmt",
            {"MDTABLEFIX_VERSION_OUTPUT": "mdtablefix 0.0.0"},
            2,
            "make install-markdown-tools",
        ),
        id="check_version",
    ),
    pytest.param(
        StoppingPoint("check-fmt", {"FAIL_MDTABLEFIX_FORMAT": "1"}, 3, None),
        id="check_formatter",
    ),
    *_near_miss_version_cases(),
]


@pytest.mark.parametrize("point", STOPPING_POINTS)
def test_a_failing_stage_stops_the_recipe_there(
    tools: FakeTools, point: StoppingPoint
) -> None:
    """A nonzero stage fails Make and no later tool runs."""
    result = _run(tools, point.target, **point.environment)
    assert result.returncode != 0, (
        f"make {point.target} passed with {point.environment}"
    )
    assert len(read_records(tools.capture)) == point.expected_calls, (
        f"make {point.target} ran past the failing stage: {result.stdout}"
    )
    if point.guidance is not None:
        assert point.guidance in result.stderr, (
            f"the version failure does not name its remedy: {result.stderr!r}"
        )


def test_a_missing_formatter_fails_before_touching_markdown(
    tools: FakeTools, tmp_path: pathlib.Path
) -> None:
    """An absent executable is reported as a pin mismatch with the install remedy."""
    missing = tmp_path / "bin" / "mdtablefix-missing"
    result = _run(tools, "fmt", mdtablefix=missing)
    assert result.returncode != 0, "make fmt passed without an mdtablefix executable"
    assert read_records(tools.capture) == [_call(tools.cargo, "fmt", "--all")]
    assert _pinned_version() in result.stderr, result.stderr
    assert "make install-markdown-tools" in result.stderr, result.stderr


def test_the_makefile_names_no_undeclared_wrapper() -> None:
    """The recipes call the declared tool directly, not a host-local wrapper."""
    makefile = MAKEFILE.read_text(encoding="utf-8")
    assert "mdformat-all" not in makefile, (
        "the Makefile still reaches an undeclared mdformat-all wrapper"
    )


def test_the_version_file_names_a_release() -> None:
    """The pin is a release-shaped value the guard can compare exactly."""
    version = _pinned_version()
    assert re.fullmatch(r"\d+\.\d+\.\d+", version), (
        f"tools/mdtablefix/VERSION is {version!r}"
    )


def _steps(job: dict[str, object]) -> list[dict[str, object]]:
    """Return a job's steps that are mappings, in order."""
    steps = job.get("steps") or []
    assert isinstance(steps, list)
    return [step for step in steps if isinstance(step, dict)]


def _install_steps(
    jobs: dict[str, dict[str, object]],
) -> list[tuple[str, int, dict[str, object]]]:
    """Return every formatter install step with its job and position."""
    return [
        (job_id, index, step)
        for job_id, job in jobs.items()
        for index, step in enumerate(_steps(job))
        if step.get("name") == INSTALL_STEP
    ]


def test_ci_installs_the_pinned_formatter_before_the_linux_check() -> None:
    """CI's version input agrees with the file the local recipes enforce.

    Exactly one step installs the formatter, so deleting the install cannot
    satisfy the contract vacuously. The step uses the shared action at a full
    commit and sits in the same job, under the same Linux guard, ahead of the
    ``make check-fmt`` that depends on it.
    """
    documents = read_workflows(WORKFLOWS)
    jobs = workflow_jobs(documents["ci.yml"])
    installs = _install_steps(jobs)
    assert len(installs) == 1, f"expected one {INSTALL_STEP!r} step, found {len(installs)}"
    job_id, install_index, install = installs[0]
    assert ACTION_PIN.fullmatch(str(install.get("uses", ""))), (
        f"{INSTALL_STEP!r} must use the shared action at a full commit SHA"
    )
    assert install.get("if") == LINUX_ONLY, (
        f"{INSTALL_STEP!r} must stay guarded to the Linux leg"
    )
    with_block = install.get("with")
    assert isinstance(with_block, dict)
    assert with_block.get("version") == _pinned_version(), (
        f"{INSTALL_STEP!r} installs {with_block.get('version')!r}, "
        f"tools/mdtablefix/VERSION pins {_pinned_version()!r}"
    )

    steps = _steps(jobs[job_id])
    checks = [index for index, step in enumerate(steps) if step.get("run") == "make check-fmt"]
    assert len(checks) == 1, f"expected one 'make check-fmt' step, found {len(checks)}"
    check = steps[checks[0]]
    assert check.get("if") == LINUX_ONLY, (
        "the Markdown check must stay guarded to the Linux leg"
    )
    assert install_index < checks[0], (
        f"{INSTALL_STEP!r} runs after the check that needs it"
    )