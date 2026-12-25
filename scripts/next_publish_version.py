#!/usr/bin/env -S uv run
# /// script
# requires-python = ">=3.13"
# dependencies = []
# ///
"""Print the next version no workspace crate has published to crates.io.

A publish dry run is only meaningful at a version the registry does not hold:
`cargo package` verifies each crate against the registry's copy of its sibling
crates, and between releases the workspace carries API those copies lack. The
dry-run job therefore bumps the workspace to the version this script prints,
inside the CI checkout and nowhere else, before it runs `lading publish`.

The version is the next patch above the highest of the workspace version and
every stable version any crate in `lading.toml`'s publish order has on the
crates.io sparse index. A candidate any crate already holds is skipped.

Examples
--------
    ./scripts/next_publish_version.py --workspace-root .
"""

from __future__ import annotations

import argparse
import functools
import json
import sys
import tomllib
import typing as typ
import urllib.error
import urllib.request
from collections.abc import Callable
from pathlib import Path

#: The crates.io sparse index; each crate's file lists every published version.
INDEX_URL = "https://index.crates.io"

#: Network timeout, in seconds, for one index lookup.
TIMEOUT_SECONDS = 30

Version = tuple[int, int, int]

#: Fetches the published versions of one crate; the tests substitute it.
Fetcher = Callable[[str], list[str]]

#: Opens one index request; the tests substitute it for the network.
Opener = Callable[..., typ.Any]


def index_path(crate: str) -> str:
    """Return the sparse-index path for *crate*.

    Parameters
    ----------
    crate
        The crate name; the index files it in lower case.

    Returns
    -------
    str
        The path below the index root.

    Examples
    --------
    >>> index_path("ortho_config")
    'or/th/ortho_config'
    >>> index_path("cargo-orthohelp")
    'ca/rg/cargo-orthohelp'
    >>> index_path("abc")
    '3/a/abc'
    >>> index_path("ab")
    '2/ab'
    """
    name = crate.lower()
    if len(name) <= 2:
        return f"{len(name)}/{name}"
    if len(name) == 3:
        return f"3/{name[0]}/{name}"
    return f"{name[:2]}/{name[2:4]}/{name}"


def parse_stable(version: str) -> Version | None:
    """Return *version* as a tuple, or `None` for a prerelease or odd form.

    Parameters
    ----------
    version
        A version string as the index or a manifest states it.

    Returns
    -------
    Version | None
        `(major, minor, patch)` for a plain `X.Y.Z`, otherwise `None`.

    Examples
    --------
    >>> parse_stable("0.12.0")
    (0, 12, 0)
    >>> parse_stable("0.5.0-beta2") is None
    True
    """
    parts = version.split(".")
    if len(parts) != 3 or not all(part.isdigit() for part in parts):
        return None
    major, minor, patch = (int(part) for part in parts)
    return (major, minor, patch)


def fetch_published(crate: str, opener: Opener = urllib.request.urlopen) -> list[str]:
    """Return every version of *crate* on the sparse index; none if absent.

    Parameters
    ----------
    crate
        The crate to look up.
    opener
        Opens the index request and returns a readable context manager.

    Returns
    -------
    list[str]
        The versions in index order, yanked ones included; empty when the
        index does not hold the crate.

    Raises
    ------
    urllib.error.HTTPError
        The index answered with any error status other than 404.
    urllib.error.URLError
        The index could not be reached.
    """
    request = urllib.request.Request(  # noqa: S310 - fixed https index URL
        f"{INDEX_URL}/{index_path(crate)}",
        headers={"User-Agent": "workspace-publish-dry-run"},
    )
    try:
        with opener(request, timeout=TIMEOUT_SECONDS) as response:
            body = response.read().decode("utf-8")
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return []
        raise
    return [json.loads(line)["vers"] for line in body.splitlines() if line.strip()]


def next_unpublished(workspace_version: str, crates: list[str], fetch: Fetcher) -> str:
    """Return the next patch version that no crate in *crates* has published.

    Parameters
    ----------
    workspace_version
        The version the workspace declares now.
    crates
        The crates the publish plan names.
    fetch
        Returns the published versions of one crate.

    Returns
    -------
    str
        The next patch version, as `X.Y.Z`.

    Raises
    ------
    ValueError
        *workspace_version* is not a plain `X.Y.Z`.

    Examples
    --------
    >>> index = {"a": ["0.1.0", "0.1.1"], "b": ["0.1.0"]}
    >>> next_unpublished("0.1.0", ["a", "b"], lambda name: index[name])
    '0.1.2'
    >>> next_unpublished("0.2.0", ["a"], lambda name: index[name])
    '0.2.1'
    """
    current = parse_stable(workspace_version)
    if current is None:
        raise ValueError(f"workspace version {workspace_version!r} is not X.Y.Z")
    published: set[Version] = set()
    for crate in crates:
        for version in fetch(crate):
            parsed = parse_stable(version)
            if parsed is not None:
                published.add(parsed)
    major, minor, patch = max([current, *published])
    candidate = (major, minor, patch + 1)
    while candidate in published:
        candidate = (candidate[0], candidate[1], candidate[2] + 1)
    return ".".join(str(part) for part in candidate)


def read_plan(root: Path) -> tuple[str, list[str]]:
    """Return the workspace version and the publish order under *root*.

    Parameters
    ----------
    root
        The workspace root holding `Cargo.toml` and `lading.toml`.

    Returns
    -------
    tuple[str, list[str]]
        The workspace package version and the crates in publish order.

    Raises
    ------
    FileNotFoundError
        Either file is missing.
    KeyError
        The version or the publish order is not declared.
    tomllib.TOMLDecodeError
        Either file is not valid TOML.
    """
    manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    lading = tomllib.loads((root / "lading.toml").read_text(encoding="utf-8"))
    return manifest["workspace"]["package"]["version"], list(lading["publish"]["order"])


def package_arguments(crates: list[str]) -> str:
    """Return the `cargo package` selection for the publish plan's crates.

    Selecting them together makes Cargo verify each crate against its local
    siblings, which the registry does not yet hold at a bumped version.

    Parameters
    ----------
    crates
        The crates the publish plan names, in publish order.

    Returns
    -------
    str
        One `-p` flag per crate, separated by spaces.

    Examples
    --------
    >>> package_arguments(["a", "b-c"])
    '-p a -p b-c'
    """
    return " ".join(f"-p {crate}" for crate in crates)


def main(argv: list[str] | None = None, opener: Opener = urllib.request.urlopen) -> int:
    """Print the next unpublished version, or the package selection.

    Parameters
    ----------
    argv
        The command-line arguments; `None` reads the process's own.
    opener
        Opens each index request; see `fetch_published`.

    Returns
    -------
    int
        Zero; failures raise instead.

    Raises
    ------
    FileNotFoundError
        `Cargo.toml` or `lading.toml` is missing under the workspace root.
    KeyError
        The version or the publish order is not declared.
    tomllib.TOMLDecodeError
        Either file is not valid TOML.
    ValueError
        The workspace version is not a plain `X.Y.Z`.
    urllib.error.URLError
        The index could not be read.
    """
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--workspace-root", type=Path, default=Path.cwd())
    parser.add_argument(
        "--packages",
        action="store_true",
        help="print the cargo package selection instead of a version",
    )
    arguments = parser.parse_args(argv)
    version, crates = read_plan(arguments.workspace_root)
    if arguments.packages:
        sys.stdout.write(package_arguments(crates) + "\n")
        return 0
    fetch = functools.partial(fetch_published, opener=opener)
    sys.stdout.write(next_unpublished(version, crates, fetch) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
