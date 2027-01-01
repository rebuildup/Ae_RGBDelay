# 描画コア契約（RGBDelay）— 変更前実装の固定

- Status: Accepted（Issue #4 実装に伴い固定）
- 対象: branch `4`（base: branch `1` = `428212af2793f27e65af5fab483c55a396c7b7ba`）
- 正本: GitHub Issue #4。機械可読な契約fixtures: `verify/contract/contract.json`
- 抽出検査: `bun verify/contract/extract.ts`（ソースから再抽出して contract.json と一致確認）

本書は旧実装（`RGBDelay.cpp` 他）から抽出した**変更前の契約**である。描画コア刷新
（Issue #4）はこの契約を一切変更しない。既存の不整合は「既存不具合」として記録する
だけで修正しない（修正は別Issueで期待値を定義する）。

## 1. プラグイン識別

| 項目 | 値 | 出所 |
|---|---|---|
| 登録名 (Name) | `RGBDelay` | PiPL (.r/.rc), `RGBDELAY_NAME` |
| Match Name (コード) | `361do_RGBDelay` | `RGBDELAY_MATCH_NAME`, Mac PiPL |
| Category (コード) | `361do_plugins` | `RGBDELAY_CATEGORY` |
| Support URL (コード) | `https://github.com/rebuildup/Ae_RGBDelay` | `RGBDELAY_SUPPORT_URL` |
| Entry point | `EffectMain` | PiPL (.r/.rc), `RGBDelay.h` |
| PiPL resource ID | 16000 | `RGBDelayPiPL.r` / `Win/RGBDelayPiPL.rc` |
| バージョン | 1.1.0 (develop) build 1 / PiPL effect version `557057`（release PR で更新） | `RGBDelay.h`, PiPL |

### 1.1 既存不整合（記録のみ・修正しない）

Win と Mac の PiPL リソースは互いに、またコード定数と**一致していない**。
旧バイナリ互換のためこのまま保存する:

| 項目 | Mac (.r) | Win (.rc) | コード (RGBDelay.h) |
|---|---|---|---|
| Category | `361do` | `Hotkey lab.` | `361do_plugins` |
| Match Name | `361do_RGBDelay` | `ADBE RGBDelay` | `361do_RGBDelay` |
| OutFlags | `0x02000402` | `0x02000400`（`PIX_INDEPENDENT` 欠落） | GlobalSetup `0x02000402` |
| Support URL | `https://github.com/rebuildup/Ae_RGBDelay` | `https://www.adobe.com` | `https://github.com/rebuildup/Ae_RGBDelay` |

> Match Name は AEP の保存値に関わるため、Win 版 `ADBE RGBDelay` の維持は
> **旧AEP互換の観点で意図的**な維持対象である（変更は保存プロジェクトの互換性を壊す）。

## 2. パラメータ（順序・型・disk ID・既定値・範囲）

`ParamsSetup` が登録する順序（`RGBDELAY_INPUT`=0 …）:

| index | enum key | 型 | 名前 | 範囲/valid | 既定値 | disk ID |
|---|---|---|---|---|---|---|
| 0 | `RGBDELAY_INPUT` | layer | (Input) | — | — | — |
| 1 | `RGBDELAY_RED_DELAY` | slider | `Red Delay (frames)` | -100..100 / -100..100 | **-1** | 1 |
| 2 | `RGBDELAY_GREEN_DELAY` | slider | `Green Delay (frames)` | -100..100 / -100..100 | **-2** | 2 |
| 3 | `RGBDELAY_BLUE_DELAY` | slider | `Blue Delay (frames)` | -100..100 / -100..100 | **-3** | 3 |

- `num_params = 4`。
- `RGBDELAY_AMOUNT_DFLT`(0) は定義のみで未使用。ParamsSetup は -1/-2/-3 を直接渡す
  （既定値 0 ではない点に注意。この癖も含めて固定する）。

## 3. 対応深度と flags

- GlobalSetup: `PF_OutFlag_DEEP_COLOR_AWARE | PF_OutFlag_PIX_INDEPENDENT | PF_OutFlag_WIDE_TIME_INPUT`
  = `0x02000402`、flags2 = `PF_OutFlag2_SUPPORTS_THREADED_RENDERING` = `0x08000000`。
- 対応深度: **8bpc と 16bpc のみ**。`PF_WORLD_IS_DEEP` で 16/8 を切替。
  32bpc float 非対応（`PF_OutFlag2_FLOAT_COLOR_AWARE` を宣言しない）。
  → Rust core も depth 32 を受付拒否（`AcStatus::UnsupportedDepth`）とし、
  ホスト挙動（AE が 16bpc 以下にダウンコンバートして呼ぶ）を変えない。
- スレッド化描画対応を宣言済みのため、Rust core は並行実行安全でなければならない
  （グローバル可変状態なし・試験で担保）。

## 4. 描画経路（Render）

1. 3つの delay slider 値を読む（`u.sd.value`）。
2. `time_step <= 0` のとき `in_data->current_time` を返値として返す（既存の quirky な
   振る舞い。エラーコードではない値を返すが、そのまま保存）。
3. `safe_time_calc`: delay==0 → current_time。正の delay → 過去向き
   `current_time - delay*time_step`（アンダーフロー時 0 にクランプ）。負の delay →
   未来向き `current_time + |delay|*time_step`（`total_time - time_step` にクランプ）。
   乗算は A_long オーバーフローでクランプ。
4. チャンネルごとの時刻解決: `t == current_time` → 入力レイヤーをそのまま使用
   （checkout しない）。同一時刻は1回の `PF_CHECKOUT_PARAM` を共有
   （同時刻参照共有。最大3ソース）。最初の失敗で描画せず中断。
5. チャンネルごとのオフセット `off = output.origin - src.origin`（`safe_sub`。
   オーバーフロー時は赤ソースの `PF_COPY` へ fallback — 既存の quirky な振る舞い）。
6. `compute_fast_flag`: ソースが出力領域を完全に覆うとき境界判定を省略する
   （結果は一般経路と同一）。
7. 高速経路: R/G/B が同一 `PF_LayerDef` ポインタ・オフセット0・サイズ一致 →
   赤ソースの `PF_COPY`。
8. 通常経路: iterate8/16 suite で `RGBDelayIterateT` を全画素に適用:
   - チャンネルごとに境界判定付きでソース画素を取得（範囲外 → ゼロ画素）
   - `out.red = r.red`, `out.green = g.green`, `out.blue = b.blue`
   - `out.alpha = max(r.alpha, g.alpha, b.alpha)`（**最大α**。合計ではない）
9. cleanup: 取得に成功した `PF_CHECKOUT_PARAM` のみ、逆順に、**一度だけ** `PF_CHECKIN_PARAM`。

## 5. ホスト層 / Rust core の分担（刷新後）

| 旧処理 | 新しい所有者 |
|---|---|
| PF_Cmd dispatch / GlobalSetup / ParamsSetup / ABOUT | C++ ホスト層（変更なし） |
| delay 値読出・`safe_time_calc`・時刻解決 | C++ ホスト層 |
| `PF_CHECKOUT_PARAM` / `PF_CHECKIN_PARAM`・レイヤー寿命 | C++ ホスト層（同時刻共有・最初の失敗で中断も含む） |
| LayerDef ポインタ同一性（same_source フラグ）・深度検出 | C++ ホスト層 |
| オフセット計算（safe_sub 含む）・高速経路判定・行コピー | Rust core |
| 画素合成（境界判定・ゼロ画素・最大α） | Rust core |
| バッファ検査（長さ・stride・整列・別名・overflow） | Rust core（FFI境界） |

旧カーネルコード（`RGBDelayIterateT`, `get_channel_ptr`, `compute_fast_flag`,
`safe_sub`, refcon 構造体）は C++ から削除し、Rust 側に一元化する
（重複実装防止）。参照実装として `ref/` に旧コードを改変なく保持する。

## 6. C ABI（render-ffi）

共通骨格（`render-ffi-skeleton.rs`）の idiom を踏襲。RGBDelay は入力が
3ソース（R/G/B 各時刻）であるため、`AcParams` が3つのソース記述子を持つ
（「AcParams と dispatch のみ製品固有」の範囲内）:

```c
typedef struct AcGeometry { uint32_t width; uint32_t height; size_t row_bytes; } AcGeometry;
typedef struct AcBuffer   { uint8_t* ptr; AcGeometry geom; uint8_t depth; } AcBuffer;   /* depth: 8|16 */
typedef struct AcSource    { AcBuffer* buf; int32_t origin_x; int32_t origin_y; } AcSource;
typedef struct AcParams {
    AcSource red, green, blue;      /* チャンネルごとの参照ソース */
    int32_t  out_origin_x, out_origin_y;
    uint8_t  same_source;           /* 1 = ホストがR/G/Bを同一 PF_LayerDef と解決 */
} AcParams;

AcStatus rgbdelay_render_frame(const AcParams* params, AcBuffer* output, AcStatus* err);
```

- 深度のチャネル指定は**論理4ch premultiplied**（A/R/G/B 成分）であり、
  物理メモリ順は AE ネイティブの `PF_Pixel {alpha, red, green, blue}`（ARGB順）
  をそのまま渡す。**swizzle禁止・bit互換**（スケルトン旧記述「BGRA」は廃止）。
  depth 8 = u8×4、depth 16 = u16×4（AE 0..32768 スケール）。
  depth 32 は `UnsupportedDepth`（§3 の通り旧契約外）。
- 検査: null / 幅高さ0 / `row_bytes < width*px` / 深度不一致 / 整列（16bpp: 2byte,
  32bpp基準の慣行に従い FFI は depth8:1, 16:2） / 出力と各ソースの別名検出 /
  オーバーフローchecked / panic は `catch_unwind` で `AcStatus::Panic`。
  ソース同士の別名（同一バッファ共有）は**正当**（同時刻参照共有の本体）。
- `origin` は `A_long`（32bit）相当の `int32_t`。オフセット計算は旧 `safe_sub` の
  32bit checked セマンティクスを再現する。
- `err` は非null のとき戻り値と同一の status を受ける。

## 7. 等価性の受入基準（golden）

- `ref/` 参照harness（旧カーネルを改変なく抽出・`-O2`）が生成する
  `verify/golden/cases/*`（8/16bpp、余白stride・異原点・透過・反例込み）に
  対し、Rust core は**完全バイト一致**（整数経路）。
- 期待値の再生成: `make -C ref golden`（決定論的・CIで再現確認）。
  参照harnessは `-ffp-contract=off` 固定（GCC既定の縮約がプラットフォームで
  異なるため）。**浮動小数経路のプラットフォーム横断bit一致は旧実装の性質と
  して保証外**（FMA縮合で出力が変わり得る）。RGBDelayは整数経路（8/16bpc）
  のみで、本項は他製品との横断取り決めとして適用する。
- 32bpc は契約外のため golden 対象外（§3）。

## 8. 旧AEP互換の維持事項

- PiPL 登録名・match name（Win `ADBE RGBDelay` を含む）・category・サポートURL。
- パラメータ順序・名前・disk ID・既定値(-1/-2/-3)・範囲 → 保存値の読戻し互換。
- 出力画素: 範囲外ゼロ画素・最大α合成・深度8/16。
- バージョン番号は Issue #4 では変更しない（release PR で 1.1.0 / PiPL `557057` に更新済み）。
