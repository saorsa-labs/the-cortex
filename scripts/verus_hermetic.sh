#!/usr/bin/env bash
# Verify one crate with pinned Verus, outside the repository.
# Usage: verus_hermetic.sh <crate-dir> <json-out>
# The crate directory is copied to a fresh temp directory. CARGO_HOME is a
# fresh directory unless VERUS_CARGO_HOME is already set. RUSTUP_TOOLCHAIN
# is 1.99.1, which overrides every rust-toolchain file.
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "usage: verus_hermetic.sh <crate-dir> <json-out>" >&2
  exit 2
fi

crate=$(cd "$1" && pwd)
json_out=$2
repo=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
case "$work" in
  "$repo"|"$repo"/*)
    echo "temp dir is inside the repo: $work" >&2
    exit 1
    ;;
esac
mkdir -p "$work/crate"
tar -C "$crate" --exclude target --exclude .cargo -cf - . | tar -C "$work/crate" -xf -
if [[ -e "$work/crate/.cargo" ]]; then
  echo "copied crate still has .cargo" >&2
  exit 1
fi

if [[ -n "${VERUS_CARGO_HOME:-}" ]]; then
  export CARGO_HOME="$VERUS_CARGO_HOME"
else
  export CARGO_HOME=$(mktemp -d)
fi
export RUSTUP_TOOLCHAIN=1.99.1
export CARGO_TARGET_DIR="${VERUS_TARGET_DIR:-$work/target}"
unset RUSTC_WRAPPER || true

set +e
cargo verus verify --manifest-path "$work/crate/Cargo.toml" --locked \
  --fwd-verus-args-to roots -- --no-cheating --triggers-mode silent --output-json \
  > "$json_out"
code=$?
set -e
rm -rf "$work"
exit "$code"
