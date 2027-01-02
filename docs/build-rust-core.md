# Rust描画コアのビルドとリンク手順（Win / Mac）

- Status: Accepted（Issue #4）
- 重要: 本環境（Linux x86_64・AE SDK無し）では **実SDKでのC++ compile検証は実施
  できない**。この文書の Win/Mac 定義変更は **「レビュー済み・未compile検証」** と
  する（ADR-0003 §NOT_RUN 4）。token更新後のCI compile検証で確定させる。
- Rust側（`crates/` workspace）は SDK 不要で `cargo fmt/clippy/test` 全greenを
  本ブランチで実施済み（PR本文の証跡参照）。

## 構成

| 層 | 場所 | 内容 |
|---|---|---|
| 純粋コア | `crates/render-core` | 画素合成アルゴリズム。AE型に非依存。unsafe禁止 |
| C ABI | `crates/render-ffi` | `rgbdelay_render_frame`。staticlib `rgbdelay_render`。バッファ検査・catch_unwind・AcStatus |
| ホスト層 | `RGBDelay.cpp` + `AcRender.h` | SDK呼出・PF_CHECKOUT_PARAM寿命・時刻解決・same_source判定を残し、合成をFFIへ委譲 |

## Windows（`Win/RGBDelay.vcxproj`）

1. **PreBuildEvent**（Debug|x64 / Release|x64 の両構成に追加済み）:
   ```
   cd /D "$(ProjectDir)..\crates" && cargo build --release -p render-ffi
   ```
   → `core\target\release\rgbdelay_render.lib` を生成。
2. **Link**（同構成）: `AdditionalDependencies` に
   `$(ProjectDir)..\crates\target\release\rgbdelay_render.lib` を追加済み。
3. 要件: MSVCホストの `x64-pc-windows-msvc` の rustup toolchain（stable）。
   Rust 1.x の MSVC staticlib は `/MT` リンクと両立する（本プロジェクトの
   `RuntimeLibrary=MultiThreaded` 準拠）。
4. もしリンク時に未解決シンボル（`__std_*` 等の CRT 関数）が出た場合は
   `cargo build --release -p render-ffi -- --print native-static-libs` の出力に
   従って追加のシステムlibを `AdditionalDependencies` に足すこと
   （実compile検証時に確定させる項目として記録）。
5. Win32 構成は現行PiPL（CodeWin64X86）が対象外のため変更していない。

## macOS（`.config/project.yml` / XcodeGen）

1. **preBuildScripts**（`RGBDelay` target に追加済み）: arm64 + x86_64 の両
   target を `cargo build --release` し、`lipo` で
   `crates/build/core/librgbdelay_render.a`（universal）を生成。
2. **OTHER_LDFLAGS** に `$(SRCROOT)/crates/build/core/librgbdelay_render.a`
   を追加済み（依存オブジェクトより後でリンクされる）。
3. 要件: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`。
   プロジェクトの `ARCHS: "arm64 x86_64"` に合わせ universal 化している。
4. 生成物 `crates/build/` と `crates/target/` は `.gitignore` 済み。
5. XcodeGen は `mise run generate` で `.xcodeproj` を再生成すること
   （XcodeGen出力は source of truth ではない — `.config/project.yml` 参照コメント）。

## FFI 契約（変更時は両側を同期）

- 構造体 `AcGeometry` / `AcBuffer` / `AcSource` / `AcParams` / `AcStatus` の
  レイアウトは `AcRender.h`（C++側）と `crates/render-ffi/src/lib.rs`（Rust側）で
  **同一でなければならない**。契約テストは Rust 側のみを検査するため、
  C++ 側を変更したら必ず PR で対比すること。
- depth は 8/16 のみ（32bpc は旧契約外で `UnsupportedDepth`）。
- ソース同士の別名（同時刻参照共有）は正当。ソースと出力の別名は拒否。
- panic は境界を越えない（`AcStatus::Panic`）。abortしない。

## トラブルシュート

| 症状 | 対処 |
|---|---|
| `cargo` がPreBuildで見つからない | CI/ローカル双方で rustup の PATH がビルドユーザに見えることを確認 |
| リンク未解決（Win） | `--print native-static-libs`（上記4） |
| lipo失敗（Mac） | 両targetが `rustup target list --installed` にあるか確認 |
| golden テスト不一致 | `make -C ref golden` で再生成し `git diff -- verify/golden` で意図差分か確認 |
