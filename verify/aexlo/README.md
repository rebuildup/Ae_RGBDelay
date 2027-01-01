# verify/aexlo — ホスト外プラグイン比較（旧SHA版 vs 候補版）

Issue #4 受入2 の入口。`potistudio/aexlo`（AEホスト外で .aex/.plugin をロードし
描画する Rust製ランタイム）を使い、**旧SHA版と候補版を別プロセスでロード**して
同一入力を描画し、raw 出力を差分比較する Rust ドライバ（`src/main.rs`）。

## aexlo の pin（7製品共通監督裁定）

- **`aexlo = "=0.4.0"`**（crates.io、git tag v0.4.0 = d2cb2cf）。fork/patch不要。
  `Cargo.lock` を commit 済みで、CI は `cargo check --locked` で実行する。
- 根拠: 0.4.0 は linux / aarch64-apple-darwin / x86_64-pc-windows-msvc すべてで
  cargo check 通過（investigate-aexlo agent 実測）。0.1.0 の E0308 は Linux 限定
  で v0.2.0 で解消済み。master HEAD fcb4437 は lib ソースが v0.4.0 と同一のため
  追従不要。
- **0.4.0 は breaking変更あり**（World Transform合成のAE 2026実機一致化・stub
  callback の `PF_Err_INVALID_CALLBACK` 化等）。driver は 0.4.0 の API で実装
  （`Host::get().load` → `set_render_size` → `set_input_layer(Layer::<D>::from_fn)`
  → `render_frame` → `read_output::<D>`。examples/sdk_noise と同一パターン）。
- 旧SHA版と候補版は**同一 aexlo 版**で比較するため host 差は混入しない。
  **aexlo の pin を変更した場合は比較用の dump ファイルを作り直すこと。**

## 現在の実行可否

- **compile 検証: green**（`cargo check --locked` = ubuntu CI `core.yml` の
  `aexlo-driver` job で常時実行。実行のみ NOT_RUN）。
- **実行: NOT_RUN（成功扱いしない）**:
  1. 比較対象の実バイナル（旧SHA版・候補版）は実SDK build が必要で、secret
     `AE_SDK_DOWNLOAD_TOKEN` が失効しているため build 不能（ADR-0003 NOT_RUN 1）。
  2. aexlo の実行は win x64 / mac arm64 専用で、本環境（Linux x86_64）では不可。

token 更新後に `.github/workflows/verify.yml`（workflow_dispatch）で初回実行する。

## 使い方

```sh
cargo build --release --locked --manifest-path verify/aexlo/Cargo.toml
verify/aexlo/target/release/rgbdelay-aexlo-driver render \
  --plugin <plugin> --case zero_delay --depth 8 --out /tmp/rgbdelay-out.raw
verify/aexlo/target/release/rgbdelay-aexlo-driver compare \
  --old <old-binary.aex|old.plugin> --new <candidate-binary> \
  --sha-old <旧SHA> --sha-new <候補SHA>
```

ドライバの仕様:
- compare モードは**自バイナリをサブプロセスとして2プロセス起動**し、旧版・
  候補版を別プロセスでロードする。ケースごとに JSON（stdout）で分類を報告。
- 入力はドライバが決定論的に生成し、新旧**同一バイト列**を描画させる。チャネル
  は AE ネイティブ ARGB 順（swizzle なし・契約 §6）。パラメータ名
  （Red/Green/Blue Delay (frames)）をロード時に検証する**契約チェック込み**。
- ケースは Issue #4 固有条件に対応:
  - `zero_delay`（0,0,0）/ `same_time`（2,2,5）/ `three_times`（0,3,7）
    （R/G/B の時刻解決結果を遅延値で表現）
  - `first_last`（-100,100,-100: 先頭・末尾クランプ）
- 出力比較: 8/16bpc は**ネイティブ深度の raw dump 完全一致**（32bpc は旧契約
  外のためドライバが拒否）。不一致時は最初の不一致位置と差分バイト数を報告。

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

## aexlo 特有の注意（検証docs記録事項・0.4.0 で確認済み）

**aexlo の別時刻参照は同一画素になる**。0.4.0 の `param_at`（instance/params.rs）
は時刻解決のために slider 等の**値トラック**のみを置換し、レイヤパラメータ
（index 0）は同じレイヤ画素を返す。したがって `three_times` 系ケースで
「旧版と候補版は一致するが、実AE では別時刻の画素が現れる」可能性がある。
実AEでのチャンネルごとの参照フレーム番号検証は ae-a8n（実AE）で行う
（verify/ae-a8n/README.md）。この制約のため aexlo 比較は「新旧等価」の
**必要条件**であり十分条件ではない。
