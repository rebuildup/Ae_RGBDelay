# verify/golden — 旧実装由来の固定入力と期待値（Issue #4 受入1）

`cases/<case>.d<depth>/` に、旧 `RGBDelay.cpp` の画素合成カーネルを**改変なく
compile した参照harness**（`ref/`、g++ -O2）が生成した期待値をコミットしている。

- 各ケース: `input_r.raw` / `input_g.raw` / `input_b.raw`（行余白込みの生dump）、
  `output_expected.raw`（余白バイト 0xCC は「カーネルが余白に触れない」ことの
  固定も兼ねる）、`manifest.json`（寸法・stride・原点・sha256・条件・生成方法・
  baseline SHA）。
- 条件は Issue #4 固有仕様に対応（遅延ゼロ/同時刻共有/3時刻/範囲外/余白stride/
  透過/反例）。32bpc は旧契約外のため対象外（docs/spec/render-core-contract.md §3）。
- 再生成は決定論的: `make -C ref golden` → `git diff --exit-code -- verify/golden`
  （CI の core.yml でも同一手順を検証）。
- Rust core は `core/render-core/tests/golden.rs`、FFI 経由は
  `core/render-ffi/tests/golden_ffi.rs` で**バイト完全一致**を要求する。
