# ADR-0004: 描画コアの実装言語に Rust を採用する（Blood は不採用）

- Status: Accepted
- Date: 2027-01-01（Issue #4 実装）
- Related: Issue #4, SUPERVISION.md §5, docs/spec/render-core-contract.md, ADR-0005

## Context

Issue #4 は「描画の主要処理をAEなしで試験できるライブラリ」への移行を求める。
選択肢は (a) 既存C++コードのSDK脱离ライブラリ化、(b) Rust、(c) Blood（BBuf氏
作のメモリ安全性を持つC++代替言語）。Issue 本文の条件:

> Bloodへの置換は、同じカーネルで所有権と解放後アクセス防止の保証、FFI、
> 対象OSでの再現ビルド・配布、出力と性能をRust案と比較し、保証を弱めず
> 採用理由をADRで示せる場合に限る。未確認ならRustで進める。

## Decision: Rust（render-core + render-ffi）を採用。Blood は不採用。

### 根拠（Rust）

1. **所有権と解放後アクセス防止**: コンパイル時に借用規則で保証。本コアは
   `unsafe_code = "forbid"`（render-core）で純粋safe Rust として実装し、
   unsafeはFFI境界（render-ffi）のみに局所化（SAFETY comment付き）。
   AE SDK型に依存しないスライスベースAPIのため、寿命は型で証明される。
2. **FFI**: `staticlib` + `extern "C"` で Win(MSVC)/Mac 両OSにリンク可能。
   panic不全球化（catch_unwind境界）、C ABI契約を `AcRender.h` と 1:1 に文書化。
3. **対象OSでの再現ビルド・配布**: rustup stable のみで再現
   （`cargo build --release -p render-ffi`）。Win=vcxproj PreBuild、
   Mac=XcodeGen preBuildScripts+lipo（docs/build-rust-core.md）。Rust公式の
   MSVC/Apple toolchain対応は長期安定。
4. **出力互換**: 旧カーネルを改変なくcompileした参照harness（ref/）の
   golden 12ケース（6条件×深度8/16）に**バイト完全一致**（tests/golden.rs、
   FFI経由でも tests/golden_ffi.rs で同一）。契約は contract.json に機械可読
   化し再抽出検査で固定。
5. **性能**: criterion で同一入力の旧カーネル（-O2）と比較し、主要負荷
   （3時刻・境界判定経路）で中央値 +28〜42% 短縮（ADR-0005）。

### Blood が不採用の理由（保証比較の記録）

- **未確認**: 本環境で Blood の処理系・ABI安定性・配布要件（AE SDK/MSVC/
  Xcodeでの再現ビルド）を確認できなかった。Issue の条件「採用理由をADRで
  示せる場合に限る」を満たせないため、明示的に**不採用**と記録する。
- 保証比較: Rust案は所有権・解放後アクセス防止・データ競合回避をコンパイラが
  検査する（並行実行試験 green）。Blood が同等以上の保証を示す情報を得られ
  ないまま採用すれば「保証を弱めない」条件を検証できない。
- この判断は Blood の能力を否定するものではない。将来の別Issueで
  「同じカーネル・同じgolden・両OSビルド・性能比較」が提示された場合は
  再評価対象とする。

## Alternatives considered

| 選択肢 | 却下理由 |
|---|---|
| C++のままSDK脱离ライブラリ化 | 所有権・寿命・並行性の保証を型で検査できず、失敗注入/並行試験の網羅が言語レベルで支えられない。AE SDKヘッダ依存が分離し切れない |
| 32bpc float 対応の追加 | 旧契約外（PF_OutFlag2_FLOAT_COLOR_AWARE未宣言）。本Issueは互換維持が最優先のため対象外（docs/spec/render-core-contract.md §3） |

## Consequences

- 描画アルゴリズムは `core/render-core`（純粋・safe）に一元化され、旧C++カーネル
  は `RGBDelay.cpp` から削除済み。参照実装は `ref/kernel/rgbdelay_kernel.inc`
  （baseline `428212af` から byte-for-byte、`ref/check-extract.sh` で検証）。
- ホスト層（C++）は SDK呼出・PF_CHECKOUT_PARAM寿命・時刻解決のみを持ち、
  `rgbdelay_render_frame` に合成を委譲する。C++変更は本環境で compile 検証
  できないため「レビュー済み・未compile検証」（ADR-0003 NOT_RUN 4）。
