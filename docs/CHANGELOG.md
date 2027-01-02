# Changelog

All notable changes to this project are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/), and this project adheres to [Semantic Versioning](https://semver.org/).

## [1.1.0] - 2027-01-01

Release candidate on `release-1-1-0` (release PR pending user approval).

### Changed

- **描画コアの刷新（Issue #4 / PR #5, merge commit `a28f1d1`）**
  描画主要処理を薄いホスト層（C++）+ Rust コア（`crates/render-core` + `crates/render-ffi`）に移行。
  AE SDK 型に依存しない純粋な描画ライブラリとし、AE なしで試験可能に。
  - 言語採否: Rust 採用（ADR-0004）。Blood は処理系・ABI・配布要件が未確認のため不採用。
  - 旧実装との描画互換: golden 12ケース（6条件 × 深度 8/16bpc）で **byte 完全一致**
    （FFI 経由含む。整数経路は完全一致契約）。32bpc は旧契約外のため対象外。
  - 旧 AEP 互換: パラメータ順序・disk ID・match name・PiPL 登録名・既定値・範囲・深度対応は一切変更なし（契約テストで固定）。
- **最適化（ADR-0005・監督裁定 2027-01-01）**
  CI 静穏実測（run 53097727979）で主要負荷 4 構成すべてが中央値 **+11.4〜22.3%** 改善
  （目標 10% 超を全構成で充足 → 最適化完了）。light 負荷は同等（劣化なし、4k_light_d16 同等判定は監督裁定）。
  ピークメモリ 466,220 KB。
- **バージョン更新**: 1.0.0 → 1.1.0（PiPL effect version `524289` → `557057`、RGBDelay.h マクロ・Mac/Win PiPL 同期）。

### Added

- **aude-skills v0.21.0 基盤（Issue #1 / PR #2, merge commit `48ade53`）**
  constitution・organization profile・skills-lock.json（v0.21.0 `1f0a4c5` pin）・AGENTS.md dispatcher。
- **検証基盤**: `docs/render-core-contract.md`、`docs/adr/ADR-0001`〜`ADR-0005`、
  `verify/`（golden / aexlo / ae-a8n / bench 入口）、`ref/`（旧実装参照 harness）、
  `.github/workflows/core.yml`（SDK 不要の Rust コア試験 CI）。

### Not verified (NOT_RUN)

AE_SDK_DOWNLOAD_TOKEN 失効のため以下は未実施（docs/adr/ADR-0003-verification-plan.md どおり。成功扱いしない）:

- プラグイン実バイナリのビルド（build.yml）
- aexlo による旧版 vs 候補版の実ロード描画比較
- ae-a8n による実 AE 検証（実機 AE ホストなし）

→ Issue #7 で token 更新後に実施予定。

## [1.0.0]

Initial release (changelog tracking started from this version; see git history for details).
