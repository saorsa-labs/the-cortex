#!/usr/bin/env bash
# A rustc wrapper in a parent .cargo/config.toml does not run when the crate
# is copied into a fresh directory. The copied crate is the trivial fixture,
# which Verus accepts. A wrapper that exits 1 would fail the build if cargo
# still saw that config.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/repo/crate/src" "$work/repo/.cargo"
cp "$repo/tools/verus_fixtures/Cargo.toml" "$work/repo/crate/Cargo.toml"
cp "$repo/tools/verus_fixtures/Cargo.lock" "$work/repo/crate/Cargo.lock"
cp "$repo/tools/verus_fixtures/src/lib.rs" "$work/repo/crate/src/lib.rs"
cat > "$work/wrapper.sh" << 'EOF'
#!/bin/sh
echo wrapper-ran >> "$WRAPPER_STAMP"
exit 1
EOF
chmod +x "$work/wrapper.sh"
stamp=$work/stamp
: > "$stamp"
cat > "$work/repo/.cargo/config.toml" << EOF
[build]
rustc-wrapper = "$work/wrapper.sh"
EOF

export WRAPPER_STAMP=$stamp
export VERUS_CARGO_HOME=${VERUS_CARGO_HOME:-$(mktemp -d)}
export VERUS_TARGET_DIR=${VERUS_TARGET_DIR:-$(mktemp -d)}
json=$work/ok.json
bash "$repo/scripts/verus_hermetic.sh" "$work/repo/crate" "$json"
if [[ -s $stamp ]]; then
  echo "rustc wrapper ran despite the hermetic copy" >&2
  exit 1
fi
python3 - "$json" << 'PY'
import json, pathlib, sys
text = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8")
start = text.find("{")
data = json.JSONDecoder().raw_decode(text[start:])[0]
results = data["verification-results"]
if results.get("success") is not True or results.get("errors") != 0:
    raise SystemExit(f"trivial crate was not verified: {results}")
PY
echo "parent rustc wrapper had no effect"
exit 0
