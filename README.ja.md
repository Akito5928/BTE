<p align="center"><img src="assets/branding/logo.svg" alt="BTE" width="420"></p>
<h3 align="center">メディアを、色鮮やかな点字に。</h3>
<p align="center">ターミナルとブラウザで動作する、Brailleベースのメディアプレイヤー。</p>
<p align="center"><a href="https://akito5928.github.io/BTE/">BTE Webを試す</a> · <a href="https://github.com/Akito5928/BTE/releases">CLIをダウンロード</a> · <a href="README.md">English</a></p>

---

## BTEとは

BTEは、画像・GIF・動画をカラフルな点字アートに変換するメディアプレイヤーです。ネイティブのコマンドライン版と、ブラウザで動作するWeb版を提供しています。

```bash
bte video.mp4
```

## 主な特徴

- **点字レンダリング** — ターミナルではUnicode点字パターンを使用し、1文字を2 × 4ドットとして描画。
- **カラー出力** — True Color、256色、16色、モノクロのターミナル出力。
- **描画モード** — Adaptive、Luminance、Edge、Solid。
- **ディザリング** — None、Ordered、Floyd–Steinberg。
- **メディア再生** — 静止画、アニメーションGIF、動画。
- **音声とタイミング** — CLIの音声同期とPresentation Timestampに基づく動画タイミング。
- **ブラウザ版** — WebAssemblyを利用した描画と、ブラウザ標準の動画再生。
- **エクスポート** — 点字・ANSIカラー付き出力のコピー、TXT・HTMLのダウンロード。

## デモ

ブラウザから **[BTE Web](https://akito5928.github.io/BTE/)** を試せます。

<!-- 実際に動作しているアプリケーションから撮影した画像を配置してください。 -->
| CLI | Web |
|---|---|
| ![CLI動画描画](assets/screenshots/cli-video.png) | ![BTE Webデスクトップ](assets/screenshots/web-desktop.png) |

アーキテクチャ、制限事項、検証内容は[docs/web.md](docs/web.md)を参照してください。

## CLI版

[GitHub Releases](https://github.com/Akito5928/BTE/releases)から利用するプラットフォーム向けのアーカイブを取得し、展開してbteを実行してください。インストーラーは不要です。

必要なもの：ANSI対応ターミナル、Unicode点字フォント、CLIで動画を再生する場合はFFmpegとFFprobe。

### クイックスタート

```bash
bte image.png
bte animation.gif
bte video.mp4
bte render image.png
bte info video.mp4
bte doctor
```

### 再生操作

| キー | 操作 |
|---|---|
| Space | 一時停止 / 再開 |
| ← / → | 前後にシーク |
| [ / ] | 再生速度を下げる / 上げる |
| f | Fitモード切り替え |
| q | 終了 |

## BTE Web

**[BTE Web](https://akito5928.github.io/BTE/)**を開けば、CLIをインストールせずにブラウザ上でメディアを描画できます。Web版はWebAssemblyを通じてRustの描画コアを利用します。動画再生にはブラウザのHTMLVideoElementとメディアクロックを利用します。ファイルはブラウザ内で処理され、サーバーへアップロードされません。

詳しいアーキテクチャ、対応形式、制限事項、ビルド手順、テスト範囲は[docs/web.md](docs/web.md)を参照してください。

## アーキテクチャ

- **Rust** — 共通の描画・メディア処理コア。
- **WebAssembly** — Rustコアをブラウザから利用するアダプター。
- **TypeScript** — ブラウザUIとメディア操作。
- **Canvas** — ブラウザ上でカラードットを描画。

## 対応プラットフォーム

CLIはWindows、Linux、macOSを対象としています。Web版の動画コーデック対応はブラウザによって異なります。

## ソースからビルド

Rust stable 1.85以降が必要です。Web開発にはNode.js/npmとwasm32-unknown-unknownターゲットも必要です。

```bash
cargo build --release
cargo test --all-targets
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
```

Web版のビルド手順は[docs/web.md](docs/web.md)を参照してください。

## 制限事項

- CLIはURLストリーミングに対応していません。
- CLIはターミナルアプリケーションであり、GUIプレイヤーではありません。
- CLIで動画を再生するにはFFmpegとFFprobeが必要です。
- BTE Webで再生できる動画形式はブラウザ標準デコーダーに依存します。

## ライセンス

MIT License。詳細は[LICENSE](LICENSE)を参照してください。
