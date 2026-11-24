#!/usr/bin/env bash
# Each negative fixture is verified with pinned Verus and --no-cheating.
# external and unsafe_block are accepted by Verus; the narrow scanner rejects
# them. Every other fixture must be rejected by Verus itself.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
cases=$repo/tools/verus_fixtures/cases
export VERUS_CARGO_HOME=${VERUS_CARGO_HOME:-$(mktemp -d)}
export VERUS_TARGET_DIR=${VERUS_TARGET_DIR:-$(mktemp -d)}
log=$(mktemp -d)
fail=0

for src in "$cases"/*.rs; do
  name=$(basename "$src" .rs)
  stage=$(mktemp -d)
  mkdir -p "$stage/src"
  cp "$repo/tools/verus_fixtures/Cargo.toml" "$stage/Cargo.toml"
  cp "$repo/tools/verus_fixtures/Cargo.lock" "$stage/Cargo.lock"
  cp "$src" "$stage/src/lib.rs"
  json=$log/$name.json
  set +e
  bash "$repo/scripts/verus_hermetic.sh" "$stage" "$json" > "$log/$name.err" 2>&1
  code=$?
  set -e
  rm -rf "$stage"
  case $name in
    external|unsafe_block)
      if [[ $code -ne 0 ]]; then
        echo "expected Verus to accept $name (exit $code)" >&2
        fail=1
      else
        echo "ACCEPTED-BY-VERUS $name"
      fi
      ;;
    *)
      if [[ $code -eq 0 ]]; then
        echo "ACCEPTED $name" >&2
        fail=1
      else
        echo "REJECTED $name (exit $code)"
      fi
      ;;
  esac
done

if [[ $fail -ne 0 ]]; then
  echo "a negative fixture did not behave as pinned" >&2
  exit 1
fi
echo "negative fixtures matched the pinned Verus results"
