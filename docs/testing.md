# テスト

## 自動テスト（`cargo test --all-targets`）

| ファイル | 内容 |
|---|---|
| `braille_mask.rs` | 256 種のマスク、ドット配置 |
| `color_output.rs` / `color_quantization.rs` | True Color シーケンス、256 / 16 色量子化、16 進色の解析 |
| `adaptive_threshold.rs` / `render_modes.rs` | 輝度変換、適応しきい値、luminance / edge / solid、ディザ、明るさ・コントラスト |
| `aspect_ratio.rs` | contain / cover / fill、セル比率補正 |
| `config.rs` | 既定値、TOML、get/set、壊れたファイル、優先順位 |
| `frame_diff.rs` | セル / 行 / 全体の差分、カーソル移動、色の再送抑制 |
| `playback_clock.rs` | クロック、スケジューラ（待つ/表示/破棄、FPS 上限）、キー割り当て |
| `terminal_size.rs` / `terminal_restore.rs` | サイズ取得（モック）、冪等な端末復元 |
| `capabilities.rs` | 能力推定、診断、ステータス文字列 |
| `media_image.rs` | 画像形式、EXIF 向き、透過合成、壊れたファイル |
| `media_integration.rs` | ffprobe JSON、GIF（時間・オフセット・透過・Disposal・ループ）、stdin、FFmpeg 実機（CFR / VFR / シーク / 回転 / 壊れたメディア / FFmpeg なし） |
| `cli.rs` | `bte` バイナリのエンドツーエンド（引数、終了コード、出力、stdin、設定） |

FFmpeg が無い環境では FFmpeg を使うテストは `skipped` と表示して成功扱いになります。実端末や音声デバイスが必要なテストは通常の CI テストに含めていません。

## 対話再生のスモークテスト（Linux / macOS）

疑似端末で実際に `bte play` を操作します。

```bash
scripts/make-test-media.sh test-media
cargo build --release
python3 scripts/pty_smoke.py target/release/bte test-media
```

確認内容: 最後まで再生、キー操作（一時停止・シーク・速度）、`q` での終了、SIGINT / SIGTERM、端末サイズ変更、そして毎回「Alternate Screen を抜けた・カーソルを表示した」こと。

## 目視テスト

`scripts/make-test-media.sh` が生成する素材（カラーバー、グラデーション、ピクセルアート、白黒シルエット、暗い映像、高コントラスト映像、VFR、回転動画）で、各 `--render` / `--dither` / `--color` を比較してください。顔写真・風景写真・Bad Apple!! 系の映像は著作権のためリポジトリに含めていません。

## 検証状況

| 環境 | 状況 |
|---|---|
| Linux (Ubuntu 24.04, Rust 1.91, FFmpeg 6.1.1) | ビルド・clippy・fmt・全テスト・疑似端末での再生を確認。音声は ALSA の null デバイスでのみ確認 |
| Windows 10/11 | **未検証**（`ansi_support` による VT 有効化はコンパイル対象外のため未確認）。CI 定義のみ |
| macOS | **未検証**。CI 定義のみ |
| 実音声デバイスでの A/V 同期 | **未検証** |
| 実際の端末エミュレータ（Windows Terminal, iTerm2 など）での見た目 | **未検証**（疑似端末の出力バイト列のみ確認） |
