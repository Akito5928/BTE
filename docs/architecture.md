# アーキテクチャ

## パイプライン

```text
Input ──► Probe ──► Decode ──► Resize ──► Braille renderer ──► CellFrame
                                                                  │
 key input ─► Player loop ◄── master clock (audio / monotonic) ◄──┤
                    │                                             │
                    └──► FrameDiffer ──► 1 write ──► Terminal ◄───┘
```

## モジュール

| モジュール | 責務 |
|---|---|
| `cli` | clap による引数定義。`bte <INPUT>` を `play` に正規化。共通オプション（`CommonArgs`）は設定の上書き（`Override`）に変換 |
| `config` / `config::store` | 型付き設定、検証、`get`/`set`、優先順位の解決、一時ファイル経由の保存 |
| `error` | `BteError` / `ConfigError` と終了コード（`AppExitCode`） |
| `commands::*` | `play` / `render` / `info` / `doctor` / `config` の実装と共有ヘルパ |
| `media::image` / `gif` | 静止画のデコード（EXIF・アルファ合成）、GIF の合成済みフレームと時間 |
| `media::ffmpeg` | FFmpeg/FFprobe の検出、動画（RGB24）・音声（PCM）の子プロセス、`showinfo` から PTS 取得 |
| `media::probe` | FFprobe JSON → `MediaInfo`（回転・SAR・VFR 判定を含む） |
| `media::stdin` | 標準入力の上限付き一時ファイル退避 |
| `render::*` | `braille`（マスク）、`adaptive` / `luminance` / `edge` / `solid`、`dither`、`resize`（フィット計算）、`color`（True/256/16/Mono）、`frame`（`Cell` / `CellFrame`） |
| `player::clock` | 単調クロック（一時停止・シーク・速度） |
| `player::scheduler` | 待つ / 表示 / 破棄 の判定（純粋関数） |
| `player::audio` / `sync` | cpal 出力と音声クロック、マスタークロックの選択とドリフト保護 |
| `player::source` / `gif_source` / `video_source` | フレーム供給の抽象と実装（GIF はオンデマンド描画、動画は 2 スレッドのパイプライン） |
| `player` | 端末セッション、入力、スケジューリング、差分描画、ステータスバー、統計 |
| `terminal::backend` | サイズ取得、`TerminalSession`（RAII）、`FrameWriter` |
| `terminal::restore` | 端末状態の記録と冪等な復元、パニックフック |
| `terminal::diff` | ダブルバッファ差分（セル / 行 / 全体を変更率で切り替え） |
| `terminal::capabilities` / `status` | 環境変数からの能力推定、ステータス文字列 |
| `diagnostics` | `bte doctor` の検査 |

依存は `player → render / media / terminal → config / error` の一方向で、循環はありません。

## スレッド

```text
Main thread     : キー入力 / 状態 / スケジューラ / 差分描画 / 端末への書き込み
Decode thread   : FFmpeg stdout → bounded queue (3 frames)
Render thread   : resize 済み RGB → セル変換 → bounded queue (2 frames)
Audio thread    : cpal コールバック（再生位置 = 音声クロック）
Audio decoder   : FFmpeg → bounded queue (8 chunks) → コールバック
```

- すべてのキューは上限付きです。満杯になるとデコーダが待つだけでメモリは増えません。
- 停止は「停止フラグ → 受信側を drop → join」で行い、FFmpeg 子プロセスは `ChildGuard` の drop で kill されます。
- ロックを長く保持する箇所はありません（音声コールバックのみ短いロック）。

## クロック

- 音声あり: 音声デバイスが消費したサンプル数 − デバイス遅延 を基準にした位置がマスターです。
- 音声なし / 音声終了後: `Instant` ベースの単調クロック。壁時計は使いません。
- 音声クロックと単調クロックの差が 1 秒以内なら音声を採用し、単調クロックを最大 5%/秒でそちらへ寄せます。差が 1 秒を超えると音声クロックを無視します（バースト・停止の保護）。
- シーク・速度変更・リサイズ・フィット切替は「クロック停止 → デコーダ/音声を新位置で再起動 → 最初のフレームを表示 → クロック再開」で再同期します。

## 差分描画

`FrameDiffer` が前フレームを保持し、変更率が 35% 未満ならセル単位、75% 未満なら行単位、それ以上は全体を再描画します（`DiffConfig` で変更可）。1 フレーム分を 1 つの `String` に組み立て、1 回の `write` + `flush` で出力します。色の再送は直前と同じ場合に省略され、量子化後に同じ色になる差は無視されます。

## 端末復元

`TerminalSession::start` が Raw Mode / Alternate Screen / カーソル非表示を設定し、どこまで変更したかをグローバルに記録します。`Drop`、パニックフック、シグナル経由の終了のいずれでも `restore_terminal()` が同じ状態を一度だけ元に戻します（属性リセット → カーソル表示 → Alternate Screen 解除 → Raw Mode 解除）。
