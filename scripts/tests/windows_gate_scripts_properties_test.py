"""Properties the Windows gate's script helpers must hold for any input.

The two helpers parse tool output and launcher text: channel names, target
triples, quoted Windows paths, command lines. Their inputs are open-ended, so
example tests pin the shapes the repository happens to use while these
properties pin the rules those examples are instances of.

The properties are deliberately conservative where the helpers are. A launcher
token is never reinterpreted, a channel that no installed toolchain names is
reported absent rather than guessed at, and a quoted word loses at most one
pair of quotes.
"""

from __future__ import annotations

import pathlib
import string
import sys
import typing as typ

import pytest
from hypothesis import given
from hypothesis import strategies as st

SCRIPT_DIRECTORY = pathlib.Path(__file__).resolve().parents[1]
if str(SCRIPT_DIRECTORY) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIRECTORY))

# The script directory is not a package, so these imports follow the path
# insertion above; E402 is expected here and nowhere else.
import whitaker_channel_model as channel_model  # noqa: E402
import windows_complexity_probe as probe_module  # noqa: E402
import windows_gate_support as gate_support  # noqa: E402

#: A word that neither starts nor ends with a quote and holds no whitespace.
#: The flag spellings are excluded because a target triple never contains
#: them, and a word that did would make the argv property assert that the
#: command lacks the flag its own argument happens to spell.
PLAIN_WORD = st.text(
    alphabet=string.ascii_letters + string.digits + "-_./:",
    min_size=1,
    max_size=20,
).filter(lambda word: "--features" not in word)

#: A channel name shaped like a rustup channel.
CHANNEL = st.from_regex(r"nightly-[0-9]{4}-[0-9]{2}-[0-9]{2}", fullmatch=True)

#: A host qualifier, which may be any triple-shaped string.
HOST = st.from_regex(r"[a-z0-9_]+-[a-z0-9_]+-[a-z0-9_]+", fullmatch=True)


@pytest.mark.parametrize(
    "unquote",
    [gate_support.unquote],
    ids=["shared-support"],
)
@given(PLAIN_WORD)
def test_a_plain_word_survives_unchanged(unquote: typ.Callable[[str], str], word: str) -> None:
    """A word with no surrounding quote is returned as it arrived.

    The helpers unquote, not normalise: anything else would silently rewrite a
    launcher path before it is executed.
    """
    assert unquote(word) == word, f"{word!r} was rewritten"


@pytest.mark.parametrize(
    "unquote",
    [gate_support.unquote],
    ids=["shared-support"],
)
@given(PLAIN_WORD)
def test_one_quoted_pair_is_removed(unquote: typ.Callable[[str], str], word: str) -> None:
    """Exactly one enclosing pair is stripped, and only when it encloses.

    A path quoted twice stays quoted once, which is what makes `unquote`
    idempotent only up to the number of pairs actually present.
    """
    assert unquote(f'"{word}"') == word, "a double-quoted word keeps its word"
    assert unquote(f"'{word}'") == word, "a single-quoted word keeps its word"
    assert unquote(f"\"'{word}'\"") == f"'{word}'", "the outer pair only is removed"


@given(PLAIN_WORD)
def test_a_single_launcher_token_is_its_own_argv(word: str) -> None:
    """A launcher with no arguments splits to itself.

    Splitting is not a rewrite: a bare name stays a bare name, so `PATH` still
    resolves it.
    """
    assert gate_support.split_launcher(word, platform="posix") == [word], word


def test_a_posix_wrapped_launcher_keeps_literal_quotes() -> None:
    """A script argument passed to ``bash -c`` keeps its own double quotes."""
    launcher = """bash -c '"whitaker" "$@"' --"""
    tokens = gate_support.split_launcher(launcher, platform="posix")
    assert tokens == ["bash", "-c", '"whitaker" "$@"', "--"], tokens


@given(CHANNEL, HOST)
def test_a_host_qualified_identity_names_its_channel(
    channel: str, host: str
) -> None:
    """A `rustup` identity resolves to the channel it qualifies, and nothing else.

    This is the rule that keeps a musl-only install from standing as proof
    that the unqualified channel exists.
    """
    identity = f"{channel}-{host}"
    found = channel_model.resolve_toolchains(channel, [identity])
    assert found == [identity], f"{channel!r} did not resolve to {identity!r}: {found}"
    # A competing channel needs a disjoint prefix: `channel` is fixed-width
    # `nightly-YYYY-MM-DD`, so appending `x` yields a name that can never be a
    # prefix of `f"{channel}-{host}"`, whatever `host` is.
    competing = f"{channel}x"
    matched = channel_model.resolve_toolchains(competing, [identity])
    assert matched == [], (
        f"{identity!r} must not stand as proof of {competing!r}: {matched}"
    )


@given(CHANNEL, CHANNEL)
def test_candidate_channels_is_the_sorted_union(first: str, second: str) -> None:
    """The survey's candidate set is a set: both sources, ordered, no duplicates.

    Provisioning is driven by this list, so a channel dropped here is a
    channel left without the target's standard library.
    """
    candidates = channel_model.candidate_channels(first, [second])
    assert set(candidates) == {first, second}, candidates
    assert candidates == sorted(candidates), "the report order must be stable"
    assert len(candidates) == len(set(candidates)), "no channel may be listed twice"


@given(CHANNEL)
def test_a_missing_configured_channel_does_not_erase_the_staged_one(
    channel: str,
) -> None:
    """An unreadable configured channel leaves the staged channels intact.

    The configured channel is absent in exactly the interrupted-upgrade state
    the staged suites exist to survive.
    """
    retained = channel_model.candidate_channels(None, [channel])
    assert retained == [channel], (
        f"an absent configured channel dropped the staged {channel!r}: {retained}"
    )


@given(PLAIN_WORD)
def test_the_gate_command_names_its_target_and_manifest(word: str) -> None:
    """Every launch asks for the given target and for the probe crate.

    A command that lost `--target` would score the host surface, and the
    self-test's whole point is the Windows one.
    """
    command = probe_module.gate_command(
        whitaker="whitaker", target=word, over_limit=False, platform="posix"
    )
    assert command[:2] == ["whitaker", "--all"], command
    assert "--manifest-path" in command, command
    assert command.index("--target") + 1 < len(command), command
    assert command[command.index("--target") + 1] == word, command
    assert "--features" not in command, "the default build enables no feature"


@given(PLAIN_WORD)
def test_the_over_limit_direction_enables_exactly_one_feature(word: str) -> None:
    """The over-limit launch differs from the default by one named feature.

    Anything else would compare two different builds rather than two functions.
    """
    default = probe_module.gate_command(
        whitaker="whitaker", target=word, over_limit=False, platform="posix"
    )
    over = probe_module.gate_command(
        whitaker="whitaker", target=word, over_limit=True, platform="posix"
    )
    assert over[: len(default)] == default, "the over-limit launch extends the default one"
    assert over[len(default) :] == ["--features", "over_limit"], over[len(default) :]