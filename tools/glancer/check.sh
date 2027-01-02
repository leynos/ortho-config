#!/usr/bin/env bash
# Compare the published witness with the central bundle in an isolated checkout.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$stage/target}"
export CARGO_PROFILE_DEV_DEBUG=0
engine=69d3d2120ca5a31cf5c040566d20ad9c70c15e68
registry=d91a37c4e7dc215fa87d95a66f4b21ba84a4168c
bundle=or/ortho_config_macros/0.12.0
checkout_source() {
    git init -q "$stage/$1"
    git -C "$stage/$1" fetch -q --depth=1 "https://github.com/rust-glancer/$1.git" "$2"
    git -C "$stage/$1" checkout -q --detach "$2"
}

checkout_source rust-glancer "$engine"
checkout_source proc-macro-registry "$registry"
cd "$stage/rust-glancer"
# Observe parsed output only in the registry test runner. LSP never calls it.
git apply "$here/observe.patch"
cargo build --locked -p rust-glancer
bin="$CARGO_TARGET_DIR/debug/rust-glancer"
cd "$stage/proc-macro-registry"
caller="$PWD/upstream/$bundle"
cp "$here/editor_cases.toml" "expanders/$bundle/"
"$bin" registry check . "expanders/$bundle" 2>"$stage/registry.log" || {
    cat "$stage/registry.log" >&2
    exit 1
}
python3 tools/lsp_smoke.py --engine "$stage/rust-glancer" "$bin" --package ortho_config_macros

mkdir -p "$stage/check/src" "$stage/probe"
cp -R "expanders/$bundle" "$stage/probe/bundle"
cp "$here/test_cases.toml" "$stage/probe/bundle/"
cd "$stage/probe"
printf 'format = 1\n[packages]\northo_config_macros = ["bundle"]\n' > index.toml
python3 - "$root" "$caller" <<'PY'
"""Reject drift in the witness declarations, feature selection and release."""
import pathlib
import sys
import tomllib

root, caller = map(pathlib.Path, sys.argv[1:])
cases = tomllib.loads(pathlib.Path("bundle/test_cases.toml").read_text())
manifest = tomllib.loads((root / "ortho_config_macros/Cargo.toml").read_text())
dependency = tomllib.loads((caller / "Cargo.toml").read_text())["dependencies"]["ortho_config"]
if cases["version"] != manifest["package"]["version"] or dependency != "=" + cases["version"]:
    sys.exit("Review the released macro version and upstream fixture before updating the pin")
source = (caller / "lib.rs").read_text()
for case in cases["case"]:
    if case["input"] not in source:
        sys.exit(f"Caller drift for {case['export']}")
PY
"$bin" registry check . 2>"$stage/check/src/projection.rs" || {
    cat "$stage/check/src/projection.rs" >&2
    exit 1
}
cd "$stage/check"
cp "$here"/Cargo.{toml,lock} .
cp "$here/compare.rs" src/main.rs
toolchain=$(sed -n 's/^channel = "\(.*\)"/\1/p' "$root/rust-toolchain.toml")
cargo "+$toolchain" rustc --locked --lib --manifest-path "$caller/Cargo.toml" -- -Zunpretty=expanded >src/real.rs
cargo "+$toolchain" test --locked --quiet
cargo "+$toolchain" run --locked --quiet >observed.txt
diff -u "$here/known-gaps.txt" observed.txt
