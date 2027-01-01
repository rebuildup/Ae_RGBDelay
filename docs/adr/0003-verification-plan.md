# ADR-0003: 検証計画（局所試験 / aexlo / ae-a8n・NOT_RUN 基準）

- Status: Accepted
- Date: 2025-06 (Issue #1 基盤整備)
- Related: ADR-0001, Issue #4/#6（中身の実装）, SUPERVISION §1・§4・§5

## Context（環境上の確定事実）

1. **SDK 入手経路**: 許諾済み SDK は `rebuildup/my-ae-sdk-storage` release `sdk`
   （`AfterEffectsSDK_25.6_61_{win,mac}.zip`）のみ。**SDK 26.5 は入手経路に存在しない**。
   したがって CI（`.github/workflows/build.yml`）は **SDK 25.6** に整合させたまま維持する。
   PR #3 の SDK 26.5 要求は入手不可のため 25.6 整合で解消した（後述）。
2. **CI の SDK 取得は現在失敗する**: secret `AE_SDK_DOWNLOAD_TOKEN` が無効化されている。
   横断製品 Ae_Stretch の run `53090647126` で「**SDK 入手失敗**（release への到達失敗＝
   token 失効）」と「**compile 失敗**」を分離確認済み。リリース自体は存在するため、
   失敗は token 失効が原因。token 更新は user 操作のみ可能。
3. **実機**: 本作業環境は Linux x86_64。AE・macOS・Windows ホストなし。
   aexlo は Linux では稼働不可（win x64 / mac arm64 専用）。

## Decision: 検証の 3 層と入口

| 層 | 入口 | 対象 | 実行環境 |
|---|---|---|---|
| (a) 局所試験 (core) | `.github/workflows/core.yml`（SDK 不要・push/PR 常時実行） | Rust コア（`core/` workspace: fmt/clippy/test release 含む）。ただし `core/` は Issue #4/#6 で追加されるため、**無い場合は CI は skip する** | ubuntu-latest |
| (b) ホスト外比較 (aexlo) | `verify/aexlo/`（雛形。実装は Issue #4/#6）+ workflow_dispatch (win+mac matrix) | 旧 SHA 版と候補版の .aex/.plugin を別プロセスでロードし同一入力描画・差分比較 | CI (windows-latest / macos-26 arm64) |
| (c) 実 AE 検証 (ae-a8n) | `verify/ae-a8n/`（雛形。実装は Issue #4/#6） | 実 AE で旧版プロジェクトを開き値読戻し・変更・描画・固有条件確認 | AE が入った macOS/Windows ホスト |

### 失敗分類

- (a) `cargo fmt/clippy/test` の失敗。全て修正必須（品質ゲート 1）。
- (b) 未実装 suite / stub / timeout / 描画差分超過を区別して報告する
  （実装は Issue #4/#6 で `verify/aexlo/` に整備）。
- (c) ホスト側の失敗（ロード不可・パラメータ読戻し不一致・描画不一致）。
  「build 成功」は「host が受け入れた」の証明ではない。

### NOT_RUN 基準（成功扱いしない）

以下は実行できなかった事実を PR/Issue に理由付きで記録し、成功扱いしない:

1. **実バイナリの SDK build**（build.yml の mac/win job）: stale `AE_SDK_DOWNLOAD_TOKEN`
   により SDK 入手が失敗するため。入手失敗（token 失効）と compile 失敗は別物として記録する。
   token 更新後に初回実行する。
2. **aexlo 比較**: SDK 秘密更新まで CI 実行不可。また比較対象の新ビルドが無い。
3. **ae-a8n 実 AE 検証**: 本環境に AE ホストが存在しない。手順・期待結果は
   `verify/ae-a8n/` に整備し、ホスト入手後に実施する。
4. **C++ 変更の compile 検証**: 本環境（Linux・SDK 無し）では実 SDK compile が不可のため、
   C++ への変更は「**レビュー済み・未 compile 検証**」と明示し、Rust コア検証と証跡を分離する。
   token 更新後の CI compile で検証する。

### SDK 25.6 整合（PR #3 の解決）

PR #3「macOS (Apple Silicon) SDK 26.5 対応」を現行 HEAD（基準 SHA `3a60e51`）と照合した
結果、再現可能な修正（macOS ビルド足場: `project.yml`, `scripts/ae-macos.sh`,
`docs/macos-sdk.md`, `.gitignore`, mise mac tasks）を SDK **25.6** 整合に調整して独立
コミットとして折り込む。SDK 26.5 を要求する部分（docs の版記載・script の示例パス）は
25.6 に置換した。C++ 変更は PR #3 に含まれないため compile 検証対象は PiPL/スクリプト
整合のみであったが、実機ビルド検証は上記 NOT_RUN 4 の通り実施しない。

## Consequences

- token 更新まで実バイナリ系検証は全て NOT_RUN であり、実施済みとは主張しない。
- 局所試験 (a) は SDK 無しで常に走るため、基盤変更の回帰検出が途切れない。
- build.yml は維持（SDK 25.6 整合済み）。stale secret の更新手順は PR #2 本文に記録。
## runner 移行記録（macos-14 → macos-26）

- GitHub Actions の `macos-14` runner label は **2026-11-02 に retire 済み**。
  `build.yml` は `macos-26`（arm64）+ Xcode **26.6** pin に移行済み
  （移行commit: `428212af2793f27e65af5fab483c55a396c7b7ba`）。
- 情報源（2027-01-01 確認）:
  - https://github.com/actions/runner-images/issues/13518
  - https://github.com/actions/runner-images/issues/15456
- 本ADR・AGENTS.md・verify/README.md の runner 表記も `macos-26` に統一した。

