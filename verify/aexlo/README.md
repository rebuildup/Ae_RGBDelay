# verify/aexlo — ホスト外プラグイン比較（旧SHA版 vs 候補版）

Issue #4 受入2 の入口。`potistudio/aexlo`（AEホスト外で .aex/.plugin をロードし
描画する Rust製ランタイム）を使い、**旧SHA版と候補版を別プロセスでロード**して
同一入力を描画し、raw 出力を差分比較する。

## 現在の実行可否: NOT_RUN（成功扱いしない）

1. 比較対象の実バイナル（旧SHA版・候補版の .aex/.plugin）は実SDK build が必要で、
   secret `AE_SDK_DOWNLOAD_TOKEN` が失効しているため CI で build 不能
   （ADR-0003 NOT_RUN 1）。
2. aexlo は win x64 / mac arm64 専用で、本環境（Linux x86_64）では稼働不能。

token 更新後に `.github/workflows/verify.yml`（workflow_dispatch）で初回実行する。

## 使い方

```sh
bun verify/aexlo/compare.ts \
  --old <old-binary.aex|old.plugin> \
  --new <candidate-binary.aex|candidate.plugin> \
  --sha-old <旧SHA> --sha-new <候補SHA>
```

ドライバの前提:
- aexlo の起動コマンドは環境変数 `AEXLO_CMD` で与える（未設定時は
  `aexlo render --plugin <plugin> --case <case.json> --out <out.raw> --depth <8|16>`）。
  aexlo は開発中のため、CLI 形状は token 更新後の初回実行時に確認して固定する
  （TODO: aexlo CLI 形状の確定 — 確定までこの値を変えずに残す）。
- 入力ケースはドライバが決定論的に生成し、新旧**同一バイト列**を描画させる。
  ケースは Issue #4 固有条件に対応:
  - `zero_delay` / `same_time` / `three_times`（R/G/B の時刻解決結果を
    チャンネルごとの参照フレームで表現）
  - `first_last` / `out_of_range`（先頭・末尾・範囲外クランプ）
  - `checkout_fail_mid`（途中取得失敗: 描画前中断＝両版ともエラー、を比較）
- 出力比較: 8/16bpc は**raw dump 完全一致**（この効果は整数深度のみ。32bpcは
  旧契約外）。不一致時は差分画素数・最大誤差・最初の不一致位置を報告する。

## 失敗分類

| 分類 | 意味 | ドライバの判定 |
|---|---|---|
| `LOAD_ERROR` | プラグインのロード不可・PiPL不一致 | 子プロセスがロード段階で非零 exit |
| `SUITE_MISSING` | 未実装 suite の要求 | 子プロセス出力に `suite` と `missing`/`unsupported` を含む |
| `STUBBED` | suite は stub 応答 | 子プロセス出力に `stub` を含む |
| `TIMEOUT` | 描画が規定時間内に終了しない | 規定秒数（既定60s）超過で kill |
| `RENDER_DIFF` | 描画結果の差分超過 | raw dump の不一致 |
| `CRASH` | 子プロセス異常終了 | シグナル終了 |
| `OK` | 完全一致 | 上記いずれでもない |

各ケース・各深度ごとに分類を JSON で stdout に出力する（CI が証跡として
アップロード）。いずれかのケースが `OK` 以外なら非零 exit。

## aexlo 特有の注意（検証docs記録事項）

**aexlo の別時刻参照は同一画素になり得る**。aexlo は PF_CHECKOUT_PARAM の
時刻指定を簡易化して同一レイヤーバッファを返す実装があり得るため、
`three_times` 系ケースで「旧版と候補版が一致するが、実AE とは異なる」
可能性がある。実AEでの参照フレーム番号検証は ae-a8n（実AE）で行う
（verify/ae-a8n/README.md）。この制約のため aexlo 比較は「新旧等価」の
必要条件であり十分条件ではない。
