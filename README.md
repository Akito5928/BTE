# BTE

Unicode 点字文字と ANSI カラーで、画像・GIF・動画をターミナル上に表示・再生する Rust 製 CLI メディアプレイヤーです。

```bash
bte badapple.mp4        # 動画を音声と同期してターミナルに再生
```

> 正式名称（Braille Terminal Entertainment）は仮称のため、本書では単に **BTE** と表記します。

## 特徴

- **静止画**: PNG / JPEG / WebP / BMP / GIF（先頭フレーム）。EXIF の向き補正、透過合成、アスペクト比とセル比率の補正
- **GIF アニメーション**: フレーム時間・オフセット・透過・Disposal Method・ループ回数を考慮して再生
- **動画**: FFmpeg を外部プロセスとして利用（MP4 / WebM / MKV / MOV / AVI、H.264 / H.265 / VP8 / VP9 / AV1 など FFmpeg が読めるもの全般）。CFR / VFR をストリームのタイムスタンプで再生、回転メタデータと SAR に対応
- **音声と A/V 同期**: 音声デバイスのクロックをマスターに同期。音量・ミュート・再生速度（0.25x〜2.0x）・一時停止・シーク・ループ
- **描画モード**: `adaptive`（既定）/ `luminance` / `edge`（Sobel）/ `solid`、ディザリング（`ordered` / `floyd-steinberg`）、コントラスト・明るさ
- **色**: True Color / 256 色 / 16 色 / モノクロ（自動判定）
- **効率的な描画**: ダブルバッファの差分描画、1フレーム1回の書き込み、上限付きフレームキュー、フレームスキップ
- **安全な端末復元**: 正常終了・エラー・Ctrl+C・SIGINT/SIGTERM・パニックのいずれでも Raw Mode / Alternate Screen / カーソルを復元
- `bte render`（1フレーム出力）、`bte info`、`bte doctor`、`bte config`、標準入力（`bte -`）

## デモ

`assets/` に FFmpeg で生成した（著作権上の問題がない）デモ素材があります。

```bash
bte assets/colorbars.png
bte assets/demo.gif
bte assets/demo.mp4
```

`scripts/make-test-media.sh`（Windows は `.ps1`）で、カラーバー・グラデーション・ピクセルアート・シルエット・VFR・回転・暗い映像・高コントラスト映像などの目視テスト素材を生成できます。
Bad Apple!! などの外部の著作物はリポジトリに含めていません。各自でご用意ください。

## 対応 OS

Windows 10/11、Linux、macOS。検証状況は [docs/testing.md](docs/testing.md) を参照してください。

> このリポジトリの作成環境で実際に動作確認したのは **Linux（Ubuntu 24.04）のみ**です。Windows / macOS 向けの CI 設定は含まれていますが、まだ実行していません。

## インストール

### ビルド済みバイナリ

タグ（`v*`）を push すると GitHub Actions が各 OS 向けバイナリを Release に添付します（[リリース手順](docs/development.md#リリース手順)）。

### ソースから

Rust stable 1.85 以上が必要です。

```bash
cargo build --release          # target/release/bte (Windows: bte.exe)
cargo install --path .         # PATH に入れる場合
```

Linux では音声出力（cpal / ALSA）のために開発パッケージが必要です。

```bash
sudo apt install libasound2-dev pkg-config     # Debian / Ubuntu
sudo dnf install alsa-lib-devel pkgconf        # Fedora
```

## FFmpeg の導入

動画・音声の再生と `bte info` には FFmpeg と FFprobe が必要です（静止画と GIF には不要）。

| OS | コマンド |
|---|---|
| Windows | `winget install Gyan.FFmpeg` |
| macOS | `brew install ffmpeg` |
| Debian / Ubuntu | `sudo apt install ffmpeg` |
| Fedora | `sudo dnf install ffmpeg`（RPM Fusion） |

PATH 上に無い場合は `--ffmpeg <PATH>` または `bte config set ffmpeg.path <PATH>` で指定します（ffprobe は同じフォルダから探します。別の場所なら `ffmpeg.ffprobe_path`）。`bte doctor` で確認できます。

## 使い方

```bash
bte image.png                       # 静止画を表示
bte animation.gif                   # GIF を再生
bte movie.mp4                       # 動画を再生（bte play movie.mp4 と同じ）
bte render movie.mp4 --time 00:01:30   # 指定時刻の 1 フレームを出力
bte info movie.mp4                  # メディア情報
bte doctor                          # 環境診断
bte config show                     # 設定を表示
cat image.png | bte -               # 標準入力から
```

ファイル名が `play` など予約語と同じ場合は `./play` のようにパスで指定してください。

終了コード: 0 正常 / 1 一般エラー / 2 引数エラー / 3 入力ファイル / 4 未対応形式 / 5 FFmpeg 未検出 / 6 デコード失敗 / 7 端末初期化失敗 / 8 音声初期化失敗 / 9 設定エラー

### 主なオプション

| オプション | 意味 |
|---|---|
| `--width <COLS>` `--height <ROWS>` | 描画領域（既定: 端末サイズ。端末より大きくするには `--force-size`） |
| `--fit <contain\|cover\|fill>` / `--stretch` | フィット方式 / `--fit fill` の短縮 |
| `--render <adaptive\|luminance\|edge\|solid>` | 描画モード |
| `--color <auto\|truecolor\|256\|16\|mono>` / `--no-color` | 色モード |
| `--background <COLOR>` | 透過部分の背景色（`#RRGGBB` / `black` / `white`） |
| `--threshold <0..1>` `--contrast <0..4>` `--brightness <-1..1>` | 画質調整 |
| `--dither <none\|ordered\|floyd-steinberg>` | ディザリング（動画ではちらつく場合があります） |
| `--cell-aspect <VALUE>` `--scale-filter <lanczos3\|triangle\|nearest>` | セル比率 / 縮小フィルタ |
| `--fps <FPS>` | 最大表示 FPS |
| `--loop` `--start <TIME>` `--speed <0.25..2>` | ループ / 開始位置 / 速度 |
| `--volume <0..1>` `--muted` `--no-audio` | 音量 / ミュート / 音声なし |
| `--no-status` `--stats` | ステータスバー無効 / 統計表示 |
| `--no-alt-screen` `--no-frame-skip` | Alternate Screen を使わない / フレームを落とさない |
| `--ffmpeg <PATH>` | ffmpeg の場所 |
| `--strict` | 音声デバイスが使えない場合などをエラーにする |
| `--quiet` `--verbose` | 警告を抑制 / デバッグ表示（`BTE_LOG` が優先） |
| `bte render --time <TIME>` | 描画するフレームの時刻 |

`bte --help` で全オプションを確認できます。

### キー操作

| キー | 動作 |
|---|---|
| Space | 再生 / 一時停止 |
| q / Esc / Ctrl+C | 終了 |
| ← / → | 5 秒シーク（Shift で 30 秒） |
| Home / End | 先頭 / 終端付近 |
| ↑ / ↓ | 音量 ±5% |
| m | ミュート |
| `[` / `]` | 再生速度（0.25 / 0.5 / 0.75 / 1.0 / 1.25 / 1.5 / 2.0） |
| 0 | 速度 1.0x |
| l | ループ切り替え |
| i | 情報表示 |
| s | 統計表示（実測値のみ） |
| r | 再描画 |
| f | フィット方式の切り替え |

## 設定ファイル

| OS | 場所 |
|---|---|
| Windows | `%APPDATA%\bte\config.toml` |
| Linux | `$XDG_CONFIG_HOME/bte/config.toml`（未設定時 `~/.config/bte/config.toml`） |
| macOS | `~/Library/Application Support/bte/config.toml` |

優先順位は CLI 引数 > 環境変数 > 設定ファイル > 既定値です（設定に対応する環境変数は現在ありません。`BTE_LOG` はログレベル用です）。ファイルが無ければ既定値で動作し、壊れている場合はエラーを表示して**上書きしません**。保存は一時ファイル経由で行います。

```toml
[render]
mode = "adaptive"        # adaptive | luminance | edge | solid
color = "auto"           # auto | truecolor | 256 | 16 | mono
fit = "contain"          # contain | cover | fill
dither = "none"          # none | ordered | floyd-steinberg
threshold = 0.50
cell_aspect_ratio = 0.50
scale_filter = "lanczos3"

[player]
audio = true
volume = 0.80
speed = 1.00
loop_playback = false
frame_skip = true
status_bar = true

[terminal]
alternate_screen = true
hide_cursor = true
resize_debounce_ms = 150

[ffmpeg]
path = ""
ffprobe_path = ""
```

## 対応形式

| 種類 | 形式 |
|---|---|
| 静止画 | PNG, JPEG, WebP, BMP, GIF（先頭フレーム） |
| アニメーション | GIF |
| 動画・音声 | FFmpeg がデコードできるもの（AAC, MP3, Opus, Vorbis, FLAC, PCM を含む） |

ファイル形式は拡張子ではなく先頭バイトで判定します。

## 性能

実測値です（Linux コンテナ・**1 コア**・FFmpeg 6.1.1、640x360 30fps の H.264 を `--no-audio` で再生、疑似端末内、release ビルド）。映像が 30fps のため表示は 30fps が上限です。

| 描画領域 | 出力 FPS | ドロップ | 遅延 | 端末への書き込み量 |
|---|---|---|---|---|
| 80x23 | 30.3 | 0 | 0 ms | 約 156 KB/s |
| 120x29 | 30.3 | 0 | 1 ms | 約 251 KB/s |
| 160x44 | 30.3 | 0 | 1 ms | 約 501 KB/s |

| 項目 | 実測 | 目標 |
|---|---|---|
| 静止画の表示（3000x2000 PNG、160x45） | 約 0.19 s | 500 ms 以内 |
| GIF 再生開始（最初のフレーム表示まで） | 約 0.16 s | 1 s 以内 |
| 動画再生開始（最初のフレーム表示まで） | 約 0.3〜0.4 s | 2 s 以内 |
| 一時停止キー → 画面更新 | 1〜4 ms | 100 ms 以内 |
| `q` → プロセス終了 | 0〜18 ms | 即時 |

CPU 側の変換コスト（`cargo bench`）: 160x45 セルの 1 フレームのレンダリングは 1.6〜2.4 ms、全面 ANSI 出力の生成は 30〜534 µs、差分計算は 45〜510 µs です。
これらは目標値であり、全環境での保証値ではありません。端末エミュレータ自体の描画速度が実際のボトルネックになることがあります。

## 制限事項

- Windows / macOS では未検証です（CI 設定は用意済み）。実機に点字フォントが無い場合、文字が正しく表示されません。
- 音声出力は ALSA の仮想デバイスでのみ試験しました。実際のスピーカーでの聴感・A/V 同期の精度は未検証です。
- URL ストリーミング、録画、GUI、プラグインは対象外です。
- 標準入力は一度一時ファイルに保存してから再生します（上限 1 GiB。終了時に削除）。ストリームをその場で再生することはできません。
- GIF の全フレームをメモリに展開します（上限 1 GiB）。
- 音声クロックと単調クロックのずれが 1 秒を超えた場合、音声クロックを無視して単調クロックに切り替えます。
- スレッド構成は仕様の「入力と出力を別スレッド」から簡略化し、入力・スケジューリング・出力を 1 スレッドで処理しています（常に 10 ms 以内に起床）。デコードとレンダリングは別スレッドです。

## トラブルシューティング

| 症状 | 対処 |
|---|---|
| 点字が □ や ? で表示される | 点字対応フォント（DejaVu Sans Mono、Cascadia Code など）に変更。Windows は Windows Terminal を使用 |
| 色がおかしい / 縞模様 | `--color 256` または `--color 16`、`bte doctor` で確認 |
| `ffmpeg was not found` | [FFmpeg の導入](#ffmpeg-の導入)を参照 |
| 音が出ない | `bte doctor` で音声デバイスを確認。`--strict` を付けると原因が分かるエラーで終了します |
| 終了後に端末が乱れた | 通常は自動復元されます。念のため `reset` を実行してください（異常時は Issue へ） |
| 画面がちらつく | ディザリングを外す、`--fps 15` で上限を下げる、`--no-alt-screen` を試す |
| 動画が遅れる | 描画領域を小さくする（`--width` `--height`）、`--scale-filter nearest` |
| `BTE_LOG=debug bte ...` | 詳細ログを標準エラーに出力 |

## 開発

[docs/architecture.md](docs/architecture.md)（設計）、[docs/development.md](docs/development.md)（開発・リリース）、[docs/testing.md](docs/testing.md)（テスト）。

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
cargo bench
```

## ライセンス

MIT License（[LICENSE](LICENSE)）。
