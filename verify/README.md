# verify/ — 検証入口（雛形）

この階層は Issue #1（基盤整備）で作成した**入口雛形**であり、中身の実装は
後続 Issue で行う（ADR-0003 参照）。NOT_RUN の項目は成功扱いしない。

| 階層 | 役割 | 実装 Issue | 主な実行環境 |
|---|---|---|---|
| `golden/` | 固定入力と期待値（raw dump + manifest.json）。ref harness（旧 C++ 実装）生成 | #4 | ubuntu（局所） |
| `aexlo/` | 旧 SHA 版と候補版の .aex/.plugin を別プロセスでロードし同一入力描画・差分比較。失敗分類: 未実装 suite / stub / timeout / 描画差分超過 | #4/#6 | CI win x64 + mac arm64（workflow_dispatch。SDK token 更新まで NOT_RUN） |
| `ae-a8n/` | 実 AE 手順（旧版プロジェクトを開き値読戻し・変更・描画・固有条件確認） | #6 | AE が入った macOS/Windows ホスト（本環境に無く NOT_RUN） |
| `bench/` | criterion による kernel 性能測定と結果保存（results-<date>.json） | #4 | ubuntu（局所） |

## 実行の前提

- 局所試験（golden/bench）は SDK 不要: `cargo test` / criterion で実行（core/ 追加後）。
- aexlo / 実バイナリ build は CI 上の SDK 取得に依存するため、secret
  `AE_SDK_DOWNLOAD_TOKEN` が更新されるまで NOT_RUN。
- 実 AE 検証は ae-a8n 経由のみを認定する。未認定経路・fallback 禁止。
