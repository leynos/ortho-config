"""Pin the expanded lint recipes and Cargo's actual workspace membership.

The `lint` target is the repository's one canonical lint command: CI runs it
on Linux and contributors run it locally. A recipe can lose a selector flag
and the tools still exit zero over a smaller surface, so this module fails
when the rustdoc, Clippy or Whitaker arguments drift, and it refuses a
Cargo workspace member that opts out of the shared `[lints]` table.

The module reads the `lint` target through `make -n`, which prints each
recipe without running it, and compares the rustdoc, Clippy and Whitaker
argument lists exactly. It then reads Cargo metadata to learn the member set
Cargo actually resolves, including implicit members and globs, and checks
`lints.workspace = true` in every member manifest. Cargo metadata supplies
the member set, while the repository's manifest remains the source of the
`[lints]` table itself.

The Windows adapter inherits the same tables through its own checked table and
may relax only `unsafe_code`. Both nested-build warmups run the adapter's
compile-fail binary.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import json
import shlex
import subprocess
import tomllib
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]


def test_lint_runs_the_complete_workspace() -> None:
    """Make must pass explicit scope and warning denial to each tool."""
    result = subprocess.run(
        ["make", "--no-print-directory", "-n", "lint"],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
        timeout=60,
    )
    commands = [
        shlex.split(line)
        for line in result.stdout.splitlines()
        if any(
            tool in line for tool in ("cargo doc ", "cargo clippy ", "whitaker --all")
        )
    ]
    rustdoc, clippy, whitaker = commands
    assert "RUSTDOCFLAGS=-D warnings" in rustdoc, (
        f"rustdoc must deny warnings through RUSTDOCFLAGS; got {rustdoc!r}"
    )
    rustdoc_args = rustdoc[rustdoc.index("cargo") :]
    assert rustdoc_args == [
        "cargo",
        "doc",
        "--workspace",
        "--all-features",
        "--no-deps",
    ], f"unexpected rustdoc arguments: {rustdoc_args!r}"
    clippy_args = clippy[clippy.index("cargo") :]
    assert clippy_args == [
        "cargo",
        "clippy",
        "--workspace",
        "--all-targets",
        "--all-features",
        "--",
        "-D",
        "warnings",
    ], f"unexpected clippy arguments: {clippy_args!r}"
    assert whitaker == [
        "RUSTFLAGS=-D warnings",
        "whitaker",
        "--all",
        "--",
        "--workspace",
        "--all-targets",
        "--all-features",
    ], f"unexpected Whitaker arguments: {whitaker!r}"


def _require_inheritance(path: Path) -> None:
    """Reject a member that opts out of the workspace policy."""
    manifest = tomllib.loads(path.read_text(encoding="utf-8"))
    if path == ROOT / "windows_support" / "Cargo.toml":
        _require_adapter_lints(manifest["lints"])
    else:
        assert manifest.get("lints", {}).get("workspace") is True, str(path)


def _require_adapter_lints(actual: dict[str, object]) -> None:
    """The platform adapter may relax only the level of unsafe_code."""
    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    expected = workspace["workspace"]["lints"]
    assert expected["rust"]["unsafe_code"] == "forbid", (
        "the workspace must forbid unsafe_code so only the adapter can relax "
        f"it; got {expected['rust']['unsafe_code']!r}"
    )
    expected["rust"]["unsafe_code"] = "deny"
    assert actual == expected, "unexpected Windows adapter lint override"


def test_adapter_cannot_relax_other_lints() -> None:
    """Changing a second lint must invalidate the exception."""
    path = ROOT / "windows_support" / "Cargo.toml"
    actual = tomllib.loads(path.read_text(encoding="utf-8"))["lints"]
    actual["rust"]["missing_docs"] = "allow"
    with pytest.raises(AssertionError, match="unexpected Windows adapter"):
        _require_adapter_lints(actual)


def test_every_member_inherits_workspace_lints() -> None:
    """Cargo resolves implicit members and globs alongside explicit entries."""
    result = subprocess.run(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version=1"],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
        timeout=60,
    )
    metadata = json.loads(result.stdout)
    manifests = {p["id"]: Path(p["manifest_path"]) for p in metadata["packages"]}
    assert metadata["workspace_members"], (
        "cargo metadata must report a non-empty workspace membership"
    )
    for member in metadata["workspace_members"]:
        _require_inheritance(manifests[member])


@pytest.mark.parametrize(
    "manifest_text",
    [
        pytest.param("", id="no-lints-table"),
        pytest.param('[lints]\nworkspace = false\n', id="workspace-false"),
        pytest.param('[lints]\nworkspace = "true"\n', id="workspace-string"),
        pytest.param('[lints.rust]\nwarnings = "deny"\n', id="local-only"),
    ],
)
def test_missing_inheritance_fails(tmp_path: Path, manifest_text: str) -> None:
    """Every way a member can opt out of the workspace policy must fail."""
    manifest = tmp_path / "Cargo.toml"
    manifest.write_text(manifest_text, encoding="utf-8")
    with pytest.raises(AssertionError, match="Cargo.toml"):
        _require_inheritance(manifest)


@pytest.mark.parametrize("goal", ["test-warmup", "test-warmup-full"])
def test_adapter_compile_tests_are_warm(goal: str) -> None:
    """Run the actual compile-fail binary in both nested-build warmups."""
    result = subprocess.run(
        ["make", "--no-print-directory", "-n", goal],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
        timeout=60,
    )
    (command,) = [
        shlex.split(line)
        for line in result.stdout.splitlines()
        if "cargo test --locked" in line
    ]
    index = command.index("ortho_config_windows_support")
    assert command[index - 1 : index + 3] == [
        "-p",
        "ortho_config_windows_support",
        "--test",
        "compile_time",
    ], (
        f"{goal} must warm the adapter compile_time binary; got command "
        f"{command!r}"
    )
    assert "--all-features" in command, (
        f"{goal} must warm the adapter with all features; got command {command!r}"
    )
