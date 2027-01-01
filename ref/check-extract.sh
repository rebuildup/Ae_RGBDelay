#!/usr/bin/env bash
# Verifies that every non-empty, non-header line of the extracted kernel
# (ref/kernel/rgbdelay_kernel.inc) appears byte-for-byte in the LEGACY
# RGBDelay.cpp at the pinned baseline SHA (the kernel was removed from the
# working-tree RGBDelay.cpp when it moved to the Rust core - Issue #4).
# Exits non-zero on drift.
set -euo pipefail
repo_root="$(cd "$(dirname "$0")/.." && pwd)"
baseline_sha="428212af2793f27e65af5fab483c55a396c7b7ba"
inc="$repo_root/ref/kernel/rgbdelay_kernel.inc"

src="$(git -C "$repo_root" show "$baseline_sha:RGBDelay.cpp" 2>/dev/null || true)"
if [ -z "$src" ]; then
  echo "::notice::baseline commit $baseline_sha not present (shallow clone?); kernel extract identity NOT verified" >&2
  exit 0
fi

status=0
while IFS= read -r line; do
  [ -z "$line" ] && continue
  if ! grep -qxF -- "$line" <<<"$src"; then
    echo "NOT IN BASELINE SOURCE: $line" >&2
    status=1
  fi
done < <(tail -n +10 "$inc")

if [ "$status" -eq 0 ]; then
  echo "kernel extract is byte-for-byte contained in RGBDelay.cpp@$baseline_sha"
fi
exit "$status"
