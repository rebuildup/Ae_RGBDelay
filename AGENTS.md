# AGENTS.md — Ae_RGBDelay プロジェクト dispatcher

## 目的と境界
- 本プロジェクトは After Effects 用エフェクトプラグイン **RGBDelay**（Win64 / macOS arm64+x86_64）。
- ビルド対象 SDK は **After Effects SDK 25.6**（許諾済み入手経路 `rebuildup/my-ae-sdk-storage` release `sdk` のみ。SDK 26.5 は入手不可のため不採用）。
- SDK 本体・資格情報はリポジトリにコミットしない。外部パス参照のみ。

## 正本 (source of truth)
- 正本は GitHub。released state = 既定ブランチ `master`。active release branch = `release-1-1-0`。
- 仕様・決定・証跡: GitHub Issues / Pull Requests（docs/ はその同期先）。ADR は `docs/adr/`。
- 同期コピーから正本を推定しない。保証不足は停止する。

## Bootstrap
```sh
mise install            # bun / xcodegen 等のツール
mise run skills-bootstrap   # skills-lock.json から .agents/skills/ を復元
mise run test:core      # Rust コアの局所試験（core/ 追加後。Issue #4/#6）
```

## 作業の流れ
1. 担当 Issue 番号と同じ名前の branch（例: `1`）を作る。ticket PR の向き先は release ブランチ。
2. meaningful commit（`<work-prefix>: <短いtitle>`、英語）→ push → PR（本文は日本語）。
3. 変更に対応する局所検証のみ必須。重い検証は候補凍結後に集約する。
4. 一時出力は `.tmp/` 配下のみ。

## 実機・GUI 検証の境界
- 実 AE 検証は **ae-a8n 経由のみ**認定（要: AE が入った macOS/Windows ホスト）。
- ホスト外比較は aexlo（CI の win/mac matrix、workflow_dispatch）。未認定経路・fallback は禁止。
- NOT_RUN は成功扱いしない。PR/Issue に理由付きで記録する。

## Skill routing
- aude-skills の版確認・更新手順 → **skill-selection**（`mise run skills-update`）
- 仕様判断の分岐・判断返し → **engineering-decisions**（ADR 残置）
- 文章（Issue/PR/ADR）を残す前に → **writing-discipline**
- コード変更前に → **code-naming** + **system-quality**
- 検証計画・証跡 → **correctness-assurance**、統合前 → **quality-gate**
- 障害時の回復 → **agent-recovery**、debug → **debug-execution**
- PR/GitHub 手続き → **github-delivery**、新規参加者 → **onboarding**

## 担当表（Skill 名 / 使う場面 / 手動起動 path）
| Skill | 場面 | path |
|---|---|---|
| skill-selection | aude-skills 版の確認・更新 | `.agents/skills/skill-selection/SKILL.md` |
| engineering-decisions | 仕様解釈の分岐・ADR 判断返し | `.agents/skills/engineering-decisions/SKILL.md` |
| writing-discipline | Issue/PR/ADR 執筆前 | `.agents/skills/writing-discipline/SKILL.md` |
| code-naming | コード変更前の命名・構造 | `.agents/skills/code-naming/SKILL.md` |
| system-quality | コード変更前の品質設計 | `.agents/skills/system-quality/SKILL.md` |
| correctness-assurance | 検証計画・証跡の完全性 | `.agents/skills/correctness-assurance/SKILL.md` |
| quality-gate | ticket PR land 前の統合判定 | `.agents/skills/quality-gate/SKILL.md` |
| github-delivery | PR/branch/merge 手続き | `.agents/skills/github-delivery/SKILL.md` |
| agent-recovery | 停止・中断からの復帰 | `.agents/skills/agent-recovery/SKILL.md` |
| debug-execution | 不具合の再現と切り分け | `.agents/skills/debug-execution/SKILL.md` |
| onboarding | このリポジトリの初回把握 | `.agents/skills/onboarding/SKILL.md` |

上位契約: `constitution/CONSTITUTION.md` / 現行 operating model: `organization/profiles/release-driven-solo.md`
（いずれも aude-skills v0.21.0 (commit 1f0a4c5a33ad1a9d7294b98f1b15afc1de375df2) のコピー）
