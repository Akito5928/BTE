---
title: "ターミナルで画像や動画を点字表示するCLIツール「BTE」を作った"
tags:
  - Rust
  - CLI
  - WebAssembly
  - 個人開発
private: true
---

## はじめに

ターミナル上で画像や動画をUnicode点字のドットとして表示するメディアプレイヤー「BTE」を開発しています。

- GitHub: https://github.com/Akito5928/BTE
- Web版: https://akito5928.github.io/BTE/

## BTEとは

BTEはRust製のCLIメディアプレイヤーです。Unicode Braille PatternsとANSIカラーを使って、画像・GIF・動画をターミナルに描画します。

## 表示デモ

ここにリポジトリ内の実際のデモGIFを掲載する。

## 主な機能

- Unicode点字による高密度な描画
- True Colorなど複数のカラー出力モード
- Adaptive、Luminance、Edge、Solidの描画モード
- Ordered、Floyd–Steinbergのディザリング
- FFmpegを利用した動画再生
- GIF再生
- CLI動画の音声同期とPTSベースのタイミング制御

## 使い方

GitHub Releasesから環境に合ったアーカイブを取得します。

```bash
bte image.png
bte animation.gif
bte video.mp4
```

CLIで動画を再生する場合はFFmpegとFFprobeが必要です。

## Web版も公開

BTEにはブラウザから試せるWeb版もあります。

https://akito5928.github.io/BTE/

Web版はRustの描画コアをWebAssembly経由で利用します。動画再生はブラウザのHTMLVideoElementを利用し、ブラウザ内でファイルを処理します。

## 実装について

CLIとWebで描画処理を共有するため、CLI固有機能をfeatureで分離し、WebAssemblyから描画コアを利用できるようにしています。詳しい設計、制限事項、テスト内容はdocs/web.mdに記載しています。

## おわりに

BTEのソースコードとリリースはGitHubで公開しています。興味があればぜひ試してみてください。

https://github.com/Akito5928/BTE
