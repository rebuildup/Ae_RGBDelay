# ADR-0002: Skill 選定（能力→担当・見送り理由）

- Status: Accepted
- Date: 2025-06 (Issue #1 基盤整備)
- Related: ADR-0001, SUPERVISION §3

## Decision

導入する 11 skill（aude-skills v0.21.0 commit `1f0a4c5a33ad1a9d7294b98f1b15afc1de375df2`
より 10 件 + 外部 `rebuildup/writing-skills` commit
`15b4c08344be401ef06472fea839079db13c0586` より 1 件）。

### 能力→担当表

| Skill | 担当（使う場面） | 手動起動 path |
|---|---|---|
| code-naming | コード変更前の命名・構造判断 | `.agents/skills/code-naming/SKILL.md` |
| system-quality | コード変更前の品質・設計判断 | `.agents/skills/system-quality/SKILL.md` |
| github-delivery | PR/branch/merge 等 GitHub 手続き | `.agents/skills/github-delivery/SKILL.md` |
| engineering-decisions | 仕様解釈の分岐・ADR 判断返し | `.agents/skills/engineering-decisions/SKILL.md` |
| correctness-assurance | 検証計画・証跡の完全性担保 | `.agents/skills/correctness-assurance/SKILL.md` |
| quality-gate | ticket PR land 前の統合判定 | `.agents/skills/quality-gate/SKILL.md` |
| agent-recovery | 停止・中断からの作業復帰 | `.agents/skills/agent-recovery/SKILL.md` |
| debug-execution | 不具合の再現と切り分け | `.agents/skills/debug-execution/SKILL.md` |
| onboarding | リポジトリ初回把握 | `.agents/skills/onboarding/SKILL.md` |
| skill-selection | aude-skills 版の確認・更新手順 | `.agents/skills/skill-selection/SKILL.md` |
| writing-discipline | Issue/PR/ADR 等の文章執筆前 | `.agents/skills/writing-discipline/SKILL.md` |

### 見送った skill（旧 project-init 0.3.0 lock 由来 12 件）と理由

| Skill | 見送り理由 |
|---|---|
| agent-delivery-estimation | solo release-driven profile では納期見積もりを運用しない |
| design-refinement | UI/UX 系の設計反復は本 plugin（非 GUI）では常時利用がない。必要時に追加する |
| herdr-runtime | herdr host を本リポジトリの作業経路で使用しない |
| interaction-discipline | 対話調整 skill は現行 operating model のスコープ外 |
| linear-release-control | release 管理は GitHub (release-driven-solo) に一本化 |
| parallel-orchestration | 並列 orchestration は本リポジトリでは未使用 |
| policy-evaluation | 横断 policy 判断は監督セッションが保持するため製品 repo では不要 |
| sandbox-runtime | sandbox 実行経路は本リポジトリで運用しない |
| secrets-management | SDK・資格情報はコミット禁止の house rule で足りている。SDK 取得 secret は CI のみ |
| security-audit | 対象コードが小規模な現段階では quality-gate + correctness-assurance で代替 |
| security-maintenance | 脆弱性運用は公開運用開始後に別途検討する |
| worktree-workflow | worktree 分離は本リポジトリの作業流（Issue 番号 branch）で不要 |

見送り分は `bunx skills add` でいつでも再追加できる。要否の再判断は skill-selection が担当する。

## Consequences

- skills-lock.json は選定 11 件のみを pin し、復元 (`--frozen-lockfile`) が冪等になる。
- 旧 lock に残っていた hash 空エントリ（未選定 skill）は本移行で除去された。
