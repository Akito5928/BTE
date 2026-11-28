# BTE 引継ぎ文書（デバッグ担当者向け）

> この文書は実装担当の Claude が、デバッグ担当（ChatGPT など）へ渡すために書いたものです。
> **コードが唯一の正解**です。文書とコードが食い違ったらコードを信じ、気づいた点を直してください。
> 「検証済み」と書いてあるのは、Claude が Linux 上で実際に実行して確認したものだけです。

## 1. 30秒で分かる現状

- **BTE**: 画像・GIF・動画を Unicode 点字 + ANSI カラーでターミナルに表示・再生する Rust 製 CLI（v1.0.0、MIT）。最終目標は `bte badapple.mp4`（音声同期再生）。
- **Phase 1〜7 は実装済み**。`cargo fmt --check` / `cargo clippy --all-targets --all-features -- -D warnings` / `cargo test --all-targets`（204件）がすべて通る。
- **動作確認したのは Linux（Ubuntu 24.04 コンテナ、1コア、Rust 1.91、FFmpeg 6.1.1）だけ。**
  - **Windows / macOS では一度もビルド・実行していない。**（利用者の本命は Windows）
  - **実スピーカーでの音声・A/V 同期は未確認**（ALSA の null 仮想デバイスのみ）。
  - 実際の端末エミュレータ（Windows Terminal 等）での見た目は未確認（疑似端末の出力バイト列のみ確認）。
- つまり **デバッグの本丸は「Windows での実機動作」と「実音声デバイス」**。

## 2. 利用者の環境と制約（重要）

- 利用者は **Windows** で、**Python は未インストール**。PC の環境を汚したくない（ツールはフォルダ内で完結する方法を好む）。
- したがって Windows 側の手順では次を守ること。
  - `scripts/pty_run.py` / `scripts/pty_smoke.py` は **Linux/macOS 専用（Python 必須）**。Windows では使えない・勧めない。
  - **FFmpeg は PATH に入れなくてよい**。zip を適当なフォルダに展開し、`bte --ffmpeg C:\path\to\ffmpeg.exe ...` か `bte config set ffmpeg.path ...` で指定できる（ffprobe は同じフォルダから探す）。
  - Rust は `rustup` でユーザー領域（`%USERPROFILE%\.cargo`, `.rustup`）に入る。ただし **MSVC 版ツールチェーンのリンクには Visual Studio Build Tools（C++ ビルドツール）が必要**で、これだけは PC 側へのインストールになる。ビルドはユーザーが避けたい場合、GitHub Actions（`.github/workflows/ci.yml` / `release.yml`）でビルドして成果物を受け取る方法もある（未実行）。
- 設定ファイルの場所は `%APPDATA%\bte\config.toml`（`directories::BaseDirs` の config_dir + `bte`）。

## 3. 最初の10分（Windows で確認する順番）

```powershell
cargo build --release
.\target\release\bte.exe --version          # bte 1.0.0
.\target\release\bte.exe doctor             # ← 出力を丸ごと控える（ChatGPT に貼る）
.\target\release\bte.exe assets\colorbars.png
.\target\release\bte.exe assets\demo.gif    # q で終了
.\target\release\bte.exe --ffmpeg C:\ffmpeg\bin\ffmpeg.exe assets\demo.mp4
.\target\release\bte.exe --ffmpeg C:\ffmpeg\bin\ffmpeg.exe assets\demo.mp4 --no-audio --stats
```

確認する点: ①点字が表示されるか（□ なら Windows Terminal + 点字対応フォントか）②色が正しいか ③`q`/Ctrl+C 後にカーソルとプロンプトが正常に戻るか ④Space・←→・`[` `]`・`f` が効くか ⑤音が出るか・映像とずれないか。

## 4. ビルドとテスト

```bash
cargo build --release
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets          # FFmpeg が無い環境では FFmpeg 系テストは skipped と表示して成功扱い
cargo bench                       # 自作ハーネス（criterion 不使用）
BTE_LOG=debug bte ...             # ログは stderr
```

- Rust stable **1.85 以上**（edition 2024）。Linux は `libasound2-dev` と `pkg-config` が必要（cpal/ALSA）。Windows/macOS は追加ライブラリ不要のはず（未確認）。
- `Cargo.lock` はコミット対象。依存: clap(derive), thiserror, anyhow, crossterm 0.29, serde, toml 1.x, directories 6, tracing, tracing-subscriber(env-filter), image 0.25（png/jpeg/webp/bmp/gif のみ）, serde_json, **cpal 0.18**, ctrlc(termination), unicode-width, tempfile。dev: gif。
- **cpal 0.18 は新しい API**（`StreamConfig.sample_rate` が `u32`、`build_output_stream(config, cb, err_fn, None)`、`device.id()` など）。古い記事のコードは合わない。

## 5. 構成（入口になるファイル）

| パス | 責務 | 先に見るべき関数・型 |
|---|---|---|
| `src/main.rs` | 引数解析 → ログ初期化 → `app::run` → 終了コード | |
| `src/cli.rs` | clap 定義。`CommonArgs::overrides()` が CLI を設定上書きに変換、`validate()` | `Cli::into_command` |
| `src/commands/play.rs` | 入力種別（画像/GIF/動画）で分岐。対話再生なら `PlayOptions` を組み立て | `interactive` |
| `src/commands/render.rs` / `info.rs` / `doctor.rs` / `config.rs` | 各サブコマンド | |
| `src/player/mod.rs` | **対話再生のメインループ**（入力・スケジューリング・描画・ステータス） | `Player::run`, `reposition`, `handle_control` |
| `src/player/sync.rs` | マスタークロック（音声 or 単調）とドリフト保護 | `SyncClock::position` |
| `src/player/audio.rs` | cpal 出力、音声クロック（消費サンプル数 − レイテンシ） | `AudioEngine::start_source`, `Shared::fill` |
| `src/player/clock.rs` / `scheduler.rs` / `controls.rs` | 単調クロック / 待つ・表示・破棄 / キー割り当て（純粋ロジック） | `decide` |
| `src/player/video_source.rs` | FFmpeg → デコードスレッド → レンダースレッド → キュー | `VideoSource::start`, `scale_params` |
| `src/player/gif_source.rs` | GIF をオンデマンド描画（フレームごとにキャッシュ） | |
| `src/media/ffmpeg.rs` | FFmpeg 起動、`VideoDecoder`（rawvideo + showinfo の PTS）、`AudioDecoder`、`atempo_chain` | `VideoDecoder::next_frame` |
| `src/media/probe.rs` | ffprobe JSON 解析（回転・SAR・VFR） | `parse_probe_json` |
| `src/media/gif.rs` / `image.rs` / `stdin.rs` | GIF、画像（EXIF・透過合成）、stdin の一時ファイル退避 | |
| `src/render/*` | 点字マスク、各描画モード、ディザ、フィット計算、色量子化、`CellFrame` | `render_dots`, `plan_placement` |
| `src/terminal/backend.rs` | サイズ取得、`TerminalSession`（RAII）、`FrameWriter` | |
| `src/terminal/restore.rs` | 端末状態の記録と冪等な復元、パニックフック | `restore_into` |
| `src/terminal/diff.rs` | 差分描画（セル/行/全体） | `FrameDiffer::render` |
| `src/terminal/capabilities.rs` / `status.rs` | 環境変数からの能力推定 / ステータス文字列 | |
| `src/diagnostics/mod.rs` | `bte doctor` の検査 | |
| `src/config.rs`, `src/config/store.rs` | 型付き設定・検証・get/set・保存（一時ファイル + rename） | |
| `src/error.rs` | `BteError` と終了コード 0〜9 | |
| `tests/*.rs` | 単体〜CLI 統合テスト | `tests/cli.rs` は実バイナリを起動 |
| `docs/architecture.md` | 設計の詳細 | |

## 6. 設計の要点（バグ調査の前提知識）

- **クロック**: 音声ありなら音声デバイスの再生位置がマスター。差が `MAX_DRIFT = 1.0` 秒を超えたら音声クロックを無視して単調クロック（`Instant`）を使う。単調クロックは音声へ最大 `MAX_SLEW = 5%/秒` で寄せる（`sync.rs`）。
- **再同期**: シーク・速度変更・端末リサイズ・`f`（フィット切替）・ループは全部 `Player::reposition` → クロック停止 → デコーダと音声を新位置で再起動 → **最初に届いたフレームを即表示** → クロック再開。
- **キュー**: 上限付き。デコード済み 3、描画済み 2、音声チャンク 8。満杯ならデコーダが待つ。停止は「停止フラグ → 受信側 drop → join」。FFmpeg 子プロセスは `ChildGuard` の drop で kill。
- **PTS**: 動画は `-vf scale=...,showinfo` を付け、stderr の `pts_time:` を読んで各フレームに対応させる。取れない時（300ms 待ち）は `index / fps` にフォールバック。`-fps_mode passthrough`（**FFmpeg 5.1 以上が必要**。古いと失敗する）。シークは入力側 `-ss`。
- **スケーリングは FFmpeg 側**（動画）。`scale_params` が canvas とフィットから出力サイズを決める。cover は `force_original_aspect_ratio=increase,crop`、SAR≠1 は先に `scale=iw*sar:ih,setsar=1`。回転は FFmpeg の自動回転に任せ、表示寸法は ffprobe 値から計算。
- **差分描画**: 変更率 <35% セル単位 / <75% 行単位 / それ以上は全体（`DiffConfig`）。1フレーム 1 回の write + flush。量子化後に同色なら変更なし扱い。
- **端末復元**: `TerminalSession::start` が raw mode / alt screen / カーソル非表示を設定し、状態を static に記録。`Drop`・パニックフック・シグナルのどれでも `restore_terminal()` が一度だけ元に戻す。
- **スレッド**: メインスレッドが入力・スケジューリング・描画を兼ねる（仕様の「入力/出力別スレッド」からの簡略化。常に ≤10ms で起床）。デコード/レンダリング/音声は別スレッド。
- **色**: `auto` は環境変数で推定（COLORTERM/WT_SESSION/TERM）。判定不能は 256 色。**標準出力が端末でない場合は（NO_COLOR 以外）True Color**。
- **標準入力**: `bte -` は全体を一時ファイルへ退避（上限 1 GiB）してからそのパスを使う。再生中の入力は crossterm が別経由で読む前提（Linux では確認済み）。

### 主な定数・範囲

`MAX_DRIFT`=1.0s、`MAX_SLEW`=0.05、ステータス更新 250ms、リサイズのデバウンス既定 150ms（設定可）、GIF デコード後 1 GiB 上限、stdin 1 GiB 上限、`--width` 1〜1000、`--height` 1〜500、threshold 0〜1、volume 0〜1、speed 0.25〜2.0、cell_aspect 0.1〜2.0、contrast 0〜4、brightness −1〜1、fps (0,240]。速度段階 0.25/0.5/0.75/1.0/1.25/1.5/2.0。

## 7. 未検証・疑わしい箇所（Windows を中心に）

優先度の高い順。**ここを最初に疑うこと。**

1. **Windows の ANSI 有効化**: `terminal::enable_ansi_output()` が `#[cfg(windows)]` で `crossterm::ansi_support::supports_ansi()` を呼ぶ。**Windows ではコンパイルしていない**。ビルドが通らない/VT が有効にならない場合はここ。
2. **Windows での raw mode / キーイベント**: Windows は Press と Release が両方来る。`controls::map_key` は Release を無視する設計だが、実機では未確認（二重反応の有無）。
3. **Windows での標準入力パイプ + キー入力**（`type movie.mp4 | bte -`）: crossterm がコンソール入力を読めるかは未確認。駄目なら `--` ではなく一時ファイル経由の別方式を検討。
4. **一時ファイルの共有違反（Windows）**: `NamedTempFile` を開いたまま FFmpeg に同じパスを開かせている。Windows でアクセス拒否・共有違反になる可能性。
5. **cpal の Windows(WASAPI)/macOS(CoreAudio) 動作**: サンプル形式は F32/I16/U16 のみ対応（他は `AudioInit` エラー）。デバイスのサンプルレート・チャンネル数に合わせて FFmpeg が `-ar/-ac` でリサンプルする設計。**実スピーカーでの A/V ずれは未測定**。`AudioEngine::position()` はデバイスの `timestamp().playback - callback` をレイテンシとして引いている（実機でこの値が妥当かは未確認）。
6. **音声クロックの暴走/停止対策が実機で誤作動しないか**: ALSA null デバイスが実時間より速く消費したため追加した保護。実デバイスでは通常発動しないはずだが、`BTE_LOG=debug` で `audio clock disagrees with the monotonic clock` が頻発するなら要調査。
7. **レガシー conhost（Windows Terminal 以外）**: VT 非対応や点字フォント不足の可能性。`bte doctor` は推定のみ（点字フォントは検出不能と明記）。
8. **`Player::reposition` はスレッドを join する**: 停止中に FFmpeg が応答しないと一瞬 UI が止まる可能性（Linux では問題なし）。
9. **FFmpeg のバージョン差**: `-fps_mode`（5.1+）。古い FFmpeg では「デコード失敗（終了コード6）」になる。
10. **stats 行は端末幅で切れる**（80 列で `chg` あたりまで）。仕様上の動作で不具合ではない。

## 8. 症状 → 疑う場所

| 症状 | まず見る場所 |
|---|---|
| 色が出ない / 色がおかしい | `bte doctor`、`--color truecolor/256/16`、`terminal/capabilities.rs`、Windows は ANSI 有効化 |
| 終了後にプロンプトが壊れる | `terminal/restore.rs`、`backend.rs` の `Drop`、パニックの有無（`BTE_LOG=debug`） |
| 動画が出ない・終了コード 5 | FFmpeg のパス（`--ffmpeg`）、`media/ffmpeg.rs::FfmpegTools::locate` |
| 終了コード 6 | FFmpeg の stderr 末尾がエラーメッセージに入る。`-fps_mode` 非対応の古い FFmpeg を疑う |
| 映像が遅れる/ドロップ多発 | `--stats`（DEC/REN/OUT、drop、late）、`scheduler::decide`、描画領域を小さく |
| 音と映像がずれる | `BTE_LOG=debug`、`sync.rs`、`audio.rs` のレイテンシ計算、`--no-audio` で映像単体が正しいか |
| 音が出ない | `bte doctor` の Audio output、`--strict` で原因表示、サンプル形式 |
| シーク後に位置がおかしい | `Player::reposition`、`SyncClock::reposition`、`audio.rs::start_source` |
| リサイズで崩れる | `Player::apply_resize`、`FrameDiffer::invalidate/set_origin` |
| 設定が効かない | 優先順位は CLI > 環境変数 > ファイル > 既定。`commands/mod.rs::effective_config` |
| 点字が □ | フォント（DejaVu Sans Mono / Cascadia Code 等）、Windows Terminal を使う |
| 描画がちらつく | ディザ設定、`--no-alt-screen`、`--fps` で上限 |

## 9. 診断のしかた

```text
BTE_LOG=debug bte movie.mp4 2> bte.log    # ログは stderr。描画は stdout に出る
bte movie.mp4 --no-audio --stats          # 映像だけで DEC/REN/OUT fps、drop、late を実測
bte movie.mp4 --no-alt-screen             # 画面を残してデバッグしやすくする
bte render movie.mp4 --time 5 --color mono --width 60 --height 20   # 1フレームだけ確認
bte info movie.mp4                        # ffprobe の解釈（回転/SAR/VFR）を確認
bte doctor                                # 環境診断（estimated / unverified の意味に注意）
```

- 統計は **実測値のみ**（推定値は表示しない方針）。
- デバッグ依頼時に ChatGPT へ渡すとよい情報: `bte --version`、`bte doctor` の全文、OS とターミナル（Windows Terminal / conhost / iTerm2 ...）、`ffmpeg -version` の1行目、再現コマンド、`BTE_LOG=debug` の出力、終了コード。

## 10. テストの位置づけ

- 自動（`cargo test`）: 点字 256 種、色、量子化、フィット計算、描画モード、ディザ、クロック、スケジューラ、キー割り当て、差分描画、端末復元（冪等性）、設定、能力推定、診断、ffprobe JSON、GIF の合成規則（オフセット/透過/Disposal/遅延/ループ）、stdin 退避、FFmpeg 実機（CFR/VFR/シーク/回転/壊れたメディア/FFmpeg なし）、CLI 全般。
- 自動ではない: **対話再生**（疑似端末が必要）。Linux/macOS では `scripts/pty_smoke.py`（要 Python と FFmpeg）で 8 項目を確認済み（Linux のみ実行）。**Windows には対応する自動テストが無い**ので手動確認が必要。
- 端末や音声デバイスが必要なテストは通常の CI テストから分けてある。

## 11. 仕様に対して私が判断・解釈した点

- `color` の値は `auto / truecolor / 256 / 16 / mono`（仕様に明記なし）。
- 設定の範囲（speed 0.25〜2.0、cell_aspect 0.1〜2.0 など）は私の判断。
- `threshold` は「知覚的な明るさ（sRGB 再エンコード後）」基準。edge は `cutoff = max(threshold*0.5, 0.02)`。
- ディザ有効時の adaptive は、ディザ後の 2 値パターンをそのまま使う（局所適応はしない）。edge/solid ではディザ無効（警告を出す）。
- 設定ファイルが無い時は既定値で動作し、ファイルは作らない（`config set` / `reset` で作成）。壊れた設定は上書きしない（`config reset` だけが明示的に上書き）。
- `config` 系の不正なキー/値は終了コード 9、CLI オプションの不正値は 2。
- `bte doctor` は問題があっても終了コード 0。
- GIF の 10ms 以下の遅延は 100ms として扱う（ブラウザ互換）。ループ拡張が無い GIF は 1 回だけ再生。
- 端末でない標準出力に `play`（動画/アニメ）すると終了コード 7。
- スレッドはメインスレッドに入力・スケジューリング・出力を統合（§6）。

## 12. 未実装・対象外・既知の制限

- 対象外: URL ストリーミング、録画、GUI、プラグイン。
- 標準入力はストリーム再生ではなく「全部保存してから再生」。
- GIF は全フレームをメモリ展開（1 GiB まで）。
- `rayon` は使っていない（並列化の必要が無かったため）。
- CI（3 OS）とリリースワークフローは**書いただけで未実行**。`macos-13` ランナーの廃止状況などは要確認。
- LICENSE の著作権者は仮に「BTE contributors」。
- 正式名称の Entertainment は仮称のため README では単に BTE と表記。

## 13. 実測値（参考: Linux・1コア・release）

- 持続再生（640x360 30fps H.264、`--no-audio`）: 80x23 / 120x29 / 160x44 のすべてで 30.3fps、ドロップ 0、遅延 ≤1ms。
- 静止画 3000x2000 PNG → 160x45: 約 0.19s。GIF 最初のフレーム 約 0.16s。動画 最初のフレーム 約 0.3〜0.4s。
- 一時停止キー → 画面更新 1〜4ms。`q` → 終了 0〜18ms。
- `cargo bench`: 160x45 のレンダリング 1.6〜2.4ms/フレーム、全面 ANSI 生成 30〜534µs、差分計算 45〜510µs。

## 14. 修正するときのルール

- 変更後は必ず `cargo fmt` → `cargo clippy --all-targets --all-features -- -D warnings` → `cargo test --all-targets`。
- 公開 API を変えたら `tests/` と `docs/architecture.md` / `README.md` を更新。
- 未検証のことを「検証済み」と書かない。実機で確認できなかった修正はそう記録する。
- `unsafe` は使わない（`#![forbid(unsafe_code)]`）。通常処理で `unwrap()`/`expect()` を乱用しない。
- Windows のパスや空白・日本語を含むパス、`bte -`、Ctrl+C、リサイズは回帰しやすいので毎回確認する。

---

## 15. BTE Web（ブラウザ版）— 追加分

CLI のコアを WebAssembly 化し、ブラウザで動く Web 版を追加した。**CLI の挙動は変えていない**（既存テスト 204 件は全て通り、追加で 6 件）。

### 構成

| パス | 内容 |
|---|---|
| `Cargo.toml` | `cli` フィーチャー（既定 ON）を追加。端末・FFmpeg・音声・CLI 関連の依存とモジュールを `cfg(feature = "cli")` の内側へ。`[workspace]` に `crates/bte-wasm` を追加（`default-members = ["."]` なので `cargo build/test` は従来どおりルートだけ）。 |
| `src/render/export.rs` | 追加。`CellFrame::to_plain_text`（点字テキスト）と `to_html`（単体 HTML）。 |
| `src/media/gif.rs` | `decode_gif_with_limit` を追加（Web 用に上限を小さくするため）。 |
| `crates/bte-wasm/src/engine.rs` | wasm-bindgen に依存しない `Engine`（ホストで単体テスト可能）。設定の検証は CLI と同じ `Config::set` を再利用。 |
| `crates/bte-wasm/src/lib.rs` | wasm-bindgen の薄いラッパ（`Session`: `load` / `loadRgba` / `setSettings` / `renderFrame` / `renderRgba` / `plan` / `exportText|Ansi|Html` / `clear`）。 |
| `web/` | TypeScript + Vite の UI。詳細は `web/README.md` と `docs/web.md`。 |
| `scripts/build-wasm.sh` | WASM ビルド → `web/src/wasm/`（git 管理外）。 |
| `scripts/gen-web-golden.mjs` | **実際の `bte render` で**ゴールデン 42 件を生成（`web/tests/golden/`）。 |
| `.github/workflows/web.yml` | ビルド・テスト・E2E・Pages デプロイ。 |

### 動かし方

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version <Cargo.lock の wasm-bindgen と同じ> --locked   # 一致しないとビルドスクリプトが止まる
bash scripts/build-wasm.sh
cd web && npm ci && npm run dev          # 開発サーバ
npm test                                  # Node/jsdom のテスト（本物の WASM を使う）
npm run build && CHROME_PATH=... npm run e2e   # 実ブラウザ(headless Chrome)テスト
```

### 設計の要点（デバッグ時の前提）

- **描画は 1 本**: Web も `bte::render`（`render_still` / `render_dots`）を呼ぶ。出力は CLI と**バイト一致**（`web/tests/golden.test.ts`、E2E でもブラウザのコピー結果をゴールデンと比較）。描画コードを意図的に変えたら `node scripts/gen-web-golden.mjs` でゴールデンを作り直してコミットする。
- **画像/GIF**: WASM 内でデコード（EXIF・GIF 合成は CLI と同じコード）。AVIF/SVG 等は `createImageBitmap` で RGBA にして `loadRgba` へ。
- **動画**: `<video>` が再生・音声・シーク・速度・ループを担当。フレームごとに `requestVideoFrameCallback`（無ければ `requestAnimationFrame`）で `FrameGrabber` が **plan（Rust が計算した寸法とcrop）どおりに縮小**した小さな RGBA を取り、`renderRgba` へ渡す。同期の基準はブラウザのメディア時計。
- **Worker**: WASM は Web Worker 内（`src/worker.ts` + `worker-protocol.ts`）。レンダリング要求は 1 つだけ実行中にし、新しい要求は畳む（`App.requestRender` / `drain`）。Worker 不可なら本スレッドで実行。
- **描画先**: `<canvas>` に点を円として RGBA バッファへ直接描く（点字フォント不要）。コピー/エクスポートは点字文字そのもの。
- **エクスポートは画面と一致**: `App.exportWith` が実行中の描画を待ってから、エンジンが最後に描いたフレームをエクスポートする（動画再生中のエクスポートは直後のフレームを描かない）。
- **リソース解放**: `App.unloadMedia`（`<video>` の src 解除、`URL.revokeObjectURL`、イベントリスナーは `AbortController`、WASM 側は `clear`）、`App.dispose`（document リスナー解除＋エンジン破棄）。メモリが増えないことはテストあり（`engine.test.ts` の resources、E2E の heap/object URL 計測）。
- **制限**: 画像 100 MB / 36 メガピクセル、GIF デコード後 256 MiB、キャンバス 16 メガピクセル（超えるとドットサイズが自動で小さくなる）。

### 検証状況

- **検証済み**（Linux サンドボックス、Node 22、headless Chrome 158）: Rust 210 + 20 テスト、Web 158 テスト、実ブラウザ E2E 21 項目（WASM+Worker の起動、全モード × ディザ × フィット、**ブラウザの出力が CLI のゴールデンと一致**、TXT/HTML ダウンロード、GIF/動画の再生・一時停止・シーク・速度・ループ、音声のデコード、エラー処理、12 MP 写真、メモリと object URL の解放、モバイル幅のレイアウト）。
- **未検証**: Firefox / Safari / Edge、実際のスピーカーでの音（デコードされることだけ確認）、実機のタッチ操作（ビューポートのエミュレーションのみ）、GitHub Pages への実際のデプロイ（ワークフローは未実行）、長時間・高解像度動画、`requestVideoFrameCallback` が無いブラウザ（フォールバック経路は jsdom でスタブ検証のみ）、Windows でのこの Web ビルド手順（`wasm-bindgen` CLI のバイナリ入手方法が OS で異なる）。
- **注意**: 古い `wasm-opt`（apt 版 binaryen）で最適化すると WASM が壊れる（参照型テーブル）。`scripts/build-wasm.sh` は既定で `wasm-opt` を使わない（`WASM_OPT=1` で新しい binaryen のときだけ）。
