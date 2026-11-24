#!/usr/bin/env bash
# The replay must reject implemented_by and extern on their own.
# A missing theorem also exits 1, so the check looks for the attribute line.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
shim=${1:?shim}
trust=${2:?statement-olean-dir}
sysroot=$(cd "$root" && lean --print-libdir)
leanbin=$(cd "$root" && lean --print-prefix)/bin/lean
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/src/Band" "$work/impl/Band" "$work/ext/Band"
cat > "$work/src/Band/BadImpl.lean" << 'EOF'
def real : Nat := 0
@[implemented_by real]
def implFace : Nat := 0
EOF
cat > "$work/src/Band/BadExtern.lean" << 'EOF'
@[extern "c_face"]
opaque externFace : Nat
EOF

( cd "$work/src" && "$leanbin" -o "$work/impl/Band/BadImpl.olean" Band/BadImpl.lean )
( cd "$work/src" && "$leanbin" -o "$work/ext/Band/BadExtern.olean" Band/BadExtern.lean )

reject() {
  local dir=$1
  local needle=$2
  local out
  local code
  set +e
  out=$(LEAN_PATH="$sysroot:$dir:$trust" \
    "$leanbin" --load-dynlib="$shim" --run "$root/trusted/ReplayCheck.lean" "$dir" 2>&1)
  code=$?
  set -e
  if [[ $code -eq 0 ]]; then
    printf '%s\n' "$out" >&2
    echo "replay accepted $dir" >&2
    exit 1
  fi
  if ! printf '%s\n' "$out" | grep -q "$needle"; then
    printf '%s\n' "$out" >&2
    echo "replay output for $dir lacked: $needle" >&2
    exit 1
  fi
}

reject "$work/impl" "implFace is implemented_by or extern"
reject "$work/ext" "externFace is implemented_by or extern"
echo "replay rejects implemented_by and extern"
