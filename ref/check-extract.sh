#!/usr/bin/env bash
# Verifies the extracted kernel (ref/kernel/rgbdelay_kernel.inc) is an EXACT
# full-range copy of RGBDelay.cpp lines 11-163 at the pinned baseline SHA
# (the kernel was removed from the working-tree RGBDelay.cpp when it moved to
# the Rust core - Issue #4). Full-diff comparison: no line may differ in
# content or order. Exits non-zero on any drift.
set -euo pipefail
repo_root="$(cd "$(dirname "$0")/.." && pwd)"
baseline_sha="428212af2793f27e65af5fab483c55a396c7b7ba"
inc="$repo_root/ref/kernel/rgbdelay_kernel.inc"
first_src_line=11
last_src_line=163
# The .inc carries a 9-line provenance header; the kernel body starts right after.
header_lines=9
body_start=$((header_lines + 1))

if ! git -C "$repo_root" cat-file -e "$baseline_sha^{commit}" 2>/dev/null; then
  echo "::notice::baseline commit $baseline_sha not present (shallow clone?); kernel extract identity NOT verified" >&2
  exit 0
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
git -C "$repo_root" show "$baseline_sha:RGBDelay.cpp" \
  | sed -n "${first_src_line},${last_src_line}p" > "$tmp/legacy_range"
tail -n "+${body_start}" "$inc" > "$tmp/extracted"

if diff -u "$tmp/legacy_range" "$tmp/extracted" > "$tmp/diff"; then
  echo "kernel extract is an exact full-range copy of RGBDelay.cpp@$baseline_sha lines ${first_src_line}-${last_src_line}"
else
  echo "kernel extract DRIFT vs RGBDelay.cpp@$baseline_sha lines ${first_src_line}-${last_src_line}:" >&2
  cat "$tmp/diff" >&2
  exit 1
fi
