"""Pin the expanded lint recipes and Cargo's actual workspace membership."""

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
    assert "RUSTDOCFLAGS=-D warnings" in rustdoc
    assert rustdoc[rustdoc.index("cargo") :] == [
        "cargo",
        "doc",
        "--workspace",
        "--all-features",
        "--no-deps",
    ]
    assert clippy[clippy.index("cargo") :] == [
        "cargo",
        "clippy",
        "--workspace",
        "--all-targets",
        "--all-features",
        "--",
        "-D",
        "warnings",
    ]
    assert whitaker == [
        "RUSTFLAGS=-D warnings",
        "whitaker",
        "--all",
        "--",
        "--workspace",
        "--all-targets",
        "--all-features",
    ]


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
    assert expected["rust"]["unsafe_code"] == "forbid"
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
    assert metadata["workspace_members"]
    for member in metadata["workspace_members"]:
        _require_inheritance(manifests[member])


def test_missing_inheritance_fails(tmp_path: Path) -> None:
    """A member with only local lint settings must fail the policy."""
    manifest = tmp_path / "Cargo.toml"
    manifest.write_text('[lints.rust]\nwarnings = "deny"\n', encoding="utf-8")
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
    ]
    assert "--all-features" in command
