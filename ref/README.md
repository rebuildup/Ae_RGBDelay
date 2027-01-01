# ref/ — 旧実装参照harness（Issue #4）

旧 `RGBDelay.cpp` の**画素合成カーネルを改変なしでcompile**し、固定入力に対する
期待値（golden）を生成する参照harness。Rust core は生成された golden と
バイト完全一致しなければならない（`core/render-core/tests/golden.rs`）。

## 構成

| ファイル | 役割 |
|---|---|
| `kernel/rgbdelay_kernel.inc` | 旧 `RGBDelay.cpp` lines 11-163 の**逐語抽出**（ゼロ画素定数・`kMaxChannelSources`・`RGBDelayIterateRefcon`・`get_channel_ptr`・`RGBDelayIterateT`/8/16 wrapper・`safe_sub`・`compute_fast_flag`）。1行も改変していない |
| `ae_stub/ae_stub.h` | カーネルが触れる AE 型の最小stub（`PF_Pixel`/`PF_Pixel16`/`A_long`/`PF_Boolean`/`PF_Err`/`MAX`。メモリ配置はSDK準拠） |
| `harness/harness.cpp` | 固定入力生成（決定論的PRNG）・旧 `Render()` のカーネル駆動部の再現・raw dump + manifest.json 出力・bench用 `rgbdelay_ref_compose()` C ABI |
| `check-extract.sh` | `.inc` の全行が旧 `RGBDelay.cpp` に byte-for-byte 含まれることを検査 |
| `Makefile` | `make -C ref`（-O2 build）/ `make -C ref golden` / `make -C ref extract-check` |

## 使い方

```sh
make -C ref                 # -O2 release build
make -C ref golden          # verify/golden/cases/ を再生成（決定論的）
make -C ref extract-check   # 逐語抽出の検査
git diff --exit-code -- verify/golden   # 再生成がコミット済み期待値と一致すること
```

## suite呼び出しの代替箇所（列挙）

旧 `Render()` のうち、AE SDK 呼び出しに依存する部分は harness で以下の通り
**代替**した（カーネル本体 `.inc` は無改変）:

| 旧コード | 代替実装 | 理由・注意 |
|---|---|---|
| `PF_iterate8Suite1()/PF_iterate16Suite1()->iterate(...)` | 出力全面を走査する単純な per-pixel ループ（同一の (x,y) local 座標・同一 callback） | suite は AE ホスト内でのみ提供。座標系・callback 契約は同一ため合成結果は等価 |
| `PF_COPY(layer, output, nullptr, nullptr)`（高速経路・`safe_sub` overflow fallback） | `copy_layer()`: min(ソース, 出力) の画素幅ぶんの行コピー | 高速経路は前提としてサイズ一致。fallback 時のサイズ不一致での厳密な `PF_COPY` 挙動はホスト外で検証不能（ae-a8n で実機確認対象） |
| `PF_CHECKOUT_PARAM` / `PF_CHECKIN_PARAM` / `safe_time_calc` / 同時刻共有 | harness は**解決済み**のソースバッファを受け取る（golden ケースが時刻解決の結果を符号化） | ホスト層責務（Issue #4 設計どおり core 契約の外）。取得失敗時は描画前に旧実装が中断するため core への入力とならない |
| `AEFX_CLR_STRUCT` / `ERR` マクロ / `AEGP_SuiteHandler` | 不要（harness はエラー伝播を戻り値で処理） | カーネルの数理には無関係 |

## 固定入力（製品固有条件 → ケース対応）

| Issue #4 固有条件 | golden ケース |
|---|---|
| 遅延ゼロ（全チャンネル同時刻＝入力レイヤー） | `zero_delay_same_time`（共有バッファ1つ・高速経路） |
| 同時刻参照共有（R=G 共有、B 別時刻） | `same_time_partial_share` |
| 3時刻（3バッファ全部異なる） | `three_times_distinct` |
| 範囲外（先頭末尾クランプ相当の空間範囲外）→ ゼロ画素 | `offsets_out_of_bounds` |
| 途中取得失敗 | ホスト層で描画前に中断されるため core の golden 対象外。`verify/ae-a8n/` の実機手順で確認 |
| 透過・最大α | 全ケースのα格子（0 / 255 / 32768）＋ `stride_padding_alpha` |
| 反例（チャンネル入れ替え・α合計・境界off-by-oneを検出） | `counterexample_channels` |

各ケース × 深度 8/16（32bpc は旧契約外。`docs/spec/render-core-contract.md` §3）。
行末の余白（stride padding）は `0xCC` で埋め、旧実装が余白に触れないことも
golden で固定する。
