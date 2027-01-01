# ADR-0001: aude-skills v0.21.0 採用（旧 project-init 0.3.0 からの移行）

- Status: Accepted
- Date: 2027-01-01 (Issue #1 基盤整備)
- Related: PR #2, PR #3, SUPERVISION（横断共通設計）

## Context

PR #2（branch `1`）は project-init 0.3.0 によるローカル設定導入を提案していた（AGENTS.md,
constitution/CONSTITUTION.md, organization/profiles/release-driven-solo.md, mise.toml,
skills-lock.json の 5 ファイル、旧コミット `d16ab4a`〜`479f8e4`）。

`rebuildup/project-init` は `rebuildup/aude-skills` へ改名された（同一リポジトリの移行）。
横断共通設計（SUPERVISION）は全製品の共通基盤として
**aude-skills 最新正式版 v0.21.0** を採用した。

## Decision

1. 共通基盤を aude-skills **tag `v0.21.0` / commit
   `1f0a4c5a33ad1a9d7294b98f1b15afc1de375df2`** に固定して採用する。
   （実ファイル確認済み: `/home/user/work/ae-plug/repos/aude-skills` を同 SHA で checkout）
2. 移行は PR #2 の branch `1` に**移行コミットを追加**する形で行う。
   旧コミットは削除・改変せず PR 履歴に残す（差分保全）。旧 PR を直接 merge しない。
3. `bunx skills add rebuildup/aude-skills --skill <10件> --gitignore -y` と
   `bunx skills add rebuildup/writing-skills --skill writing-discipline --gitignore -y`
   を実行し、`skills-lock.json` を再生成する。外部 skill `writing-discipline` は
   `rebuildup/writing-skills` commit `15b4c08344be401ef06472fea839079db13c0586` に pin される。
4. `constitution/CONSTITUTION.md`・`organization/profiles/release-driven-solo.md` は
   v0.21.0 の実ファイルをコピーし、冒頭に出典（tag/SHA）を明記する。このリポジトリでは編集しない。
5. 見送り skill（旧 project-init 由来 12 件）は ADR-0002 に根拠を記録し lock から除外する。
   （旧lockは 19 entry・ref固定なし。commit `479f8e4` 時点の `skills-lock.json` で確認。）
6. `docs/spec/render-core-contract.md` は Issue #4（コアPR）で作成する。基盤PRでは作成しない。

## Transition dependencies（推移依存）

| 旧状態 (project-init 0.3.0) | 新状態 (aude-skills v0.21.0) |
|---|---|
| skills-lock.json: `rebuildup/project-init` 19 entry（ref固定なし・commit pin 無し） | `rebuildup/aude-skills` 10 skill + `rebuildup/writing-skills` 1 skill、commit pin + computedHash 付き |
| AGENTS.md: 旧 dispatcher | §3.1 雛形に基づく新 dispatcher（skill routing 表つき） |
| mise.toml: `bunx skills add rebuildup/project-init ...` | `bunx skills install --frozen-lockfile`（復元は lock から） |
| constitution / profile: 0.3.0 時点のコピー | v0.21.0 のコピー + 出典 header |

復元手段: 新規 checkout → `mise run skills-bootstrap`
（=`bunx skills install --frozen-lockfile`）。検証証跡は PR #2 本文参照。

## Release branch 命名の根拠

- 現行 PiPL の `AE_Effect_Version` は `524289`。これは RGBDelay.h のバージョンマクロ
  `MAJOR_VERSION=1, MINOR_VERSION=0, BUG_VERSION=0, STAGE_VERSION=PF_Stage_DEVELOP,
  BUILD_VERSION=1` から算出された **1.0.0** に一致する。
- 次の minor version は **1.1.0**。よって release branch は `release-1-1-0` とする。
- ticket PR では version bump を行わない。bump は release 手順（user 承認後）で行う。

## Consequences

- 共通基盤の版が横断 7 製品で同一に揃う。版確認・更新は skill-selection skill に routing。
- 旧 project-init の skill 選定との差分は ADR-0002 に記録済みのため追跡可能。
