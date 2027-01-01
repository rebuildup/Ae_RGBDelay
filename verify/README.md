# verify/ — 検証入口

Issue #1（基盤整備）の雛形に、Issue #4（描画コア刷新）が中身を実装した。
ADR-0003 参照。NOT_RUN の項目は成功扱いしない。

| 階層 | 役割 | 状況 | 主な実行環境 |
|---|---|---|---|
| `contract/` | 旧実装から再抽出した契約（contract.json）と一致検査（`bun verify/contract/extract.ts`） | **実装済・green** | ubuntu（局所/CI） |
| `golden/` | 固定入力と期待値（raw dump + manifest.json）。ref harness（旧 C++ カーネルを改変なく compile）が生成 | **実装済**（12ケース = 6条件×深度8/16。再現: `mise run verify:golden`） | ubuntu（局所/CI） |
| `aexlo/` | 旧 SHA 版と候補版の .aex/.plugin を別プロセスでロードし同一入力描画・差分比較（Rust driver、**aexlo `=0.4.0` pin・Cargo.lock commit**）。失敗分類: LOAD_ERROR / SUITE_MISSING / STUBBED / TIMEOUT / RENDER_DIFF / CRASH | **driver実装済・compile検証green（core.yml `aexlo-driver` job で cargo check --locked）・実行NOT_RUN**（SDK token 失効。`verify.yml` workflow_dispatch） | 実行: CI win x64 + mac arm64 / compile: ubuntu CI |
| `ae-a8n/` | 実 AE 手順（旧版プロジェクトのコピーを開き値読戻し・変更・描画・固有条件確認）。手順12段と期待結果は `ae-a8n/README.md` | **入口実装済・NOT_RUN**（AEホスト不在） | AE が入った macOS/Windows ホスト |
| `bench/` | criterion による kernel 性能測定と結果保存（results-<date>.json + 環境・コマンド・判定） | **実装済**（2027-01-01 分あり。ADR-0005） | ubuntu（局所） |

## 実行の前提

- 局所試験（contract/golden/bench）は SDK 不要: `mise run test:core` /
  `mise run verify:golden` / `mise run bench:core`。
- aexlo / 実バイナリ build は CI 上の SDK 取得に依存するため、secret
  `AE_SDK_DOWNLOAD_TOKEN` が更新されるまで NOT_RUN。
- 実 AE 検証は ae-a8n 経由のみを認定する。未認定経路・fallback 禁止。
