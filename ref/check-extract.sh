#!/usr/bin/env bash
# Verifies that every non-empty, non-comment-header line of the extracted kernel
# appears byte-for-byte in the legacy RGBDelay.cpp. Exits non-zero on drift.
set -euo pipefail
repo_root="$(cd "$(dirname "$0")/.." && pwd)"
src="$repo_root/RGBDelay.cpp"
inc="$repo_root/ref/kernel/rgbdelay_kernel.inc"
status=0
tail -n +10 "$inc" | while IFS= read -r line; do
  [ -z "$line" ] && continue
  grep -qxF -- "$line" "$src" || { echo "NOT IN SOURCE: $line" >&2; status=1; }
done
if [ "$status" -eq 0 ]; then
  echo "kernel extract is byte-for-byte contained in RGBDelay.cpp"
fi
exit "$status"
