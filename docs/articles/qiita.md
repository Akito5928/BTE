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

ターミナル上で画像や動画をUnicode点字のドットとして表示するメディアプレイヤー「BTE（Braille Terminal Explorer）」を開発しています。

画像を文字で表現するツールはいくつかありますが、BTEではUnicode Braille Patternsを使い、点の組み合わせとANSIカラーでメディアを描画します。

- GitHub: https://github.com/Akito5928/BTE
- Web版: https://akito5928.github.io/BTE/

## デモ

![BTE CLI demo](https://raw.githubusercontent.com/Akito5928/BTE/main/assets/demo.gif)

## BTEの主な機能

- Unicode点字による高密度な描画
- True Color、256色、16色、モノクロのカラー出力
- Adaptive、Luminance、Edge、Solidの描画モード
- Ordered、Floyd–Steinbergなどのディザリング
- 画像・GIF・動画の表示と再生
- CLI動画再生時の音声同期とPresentation Timestampベースのタイミング制御

CLIはWindows、Linux、macOSを対象としています。動画を再生する場合はFFmpegとFFprobeが必要です。

## 使い方

GitHub Releasesから利用する環境に合ったアーカイブを取得し、展開して実行します。

```bash
bte image.png
bte animation.gif
bte video.mp4
```

画像を一度だけ描画したい場合は、次のように使えます。

```bash
bte render image.png
```

## ブラウザ版も公開

BTEには、インストールせずにブラウザから試せるWeb版もあります。

https://akito5928.github.io/BTE/

Web版はRustの描画コアをWebAssembly経由で利用します。描画処理はWeb Workerで実行し、動画再生にはブラウザの`HTMLVideoElement`を利用しています。動画形式はブラウザのデコーダー対応状況に依存します。

ファイルはブラウザ内で処理され、サーバーへアップロードされません。

## CLIとWebで描画処理を共有する

CLIとWebで描画結果がずれないように、描画ロジックを共通のRustコアに集約しています。Web側ではWebAssemblyアダプターを通して同じ処理を呼び出します。

実際の`bte render`から生成した42件のGolden Fixtureを使い、CLIとWebAssemblyの出力を比較しています。設計やテスト範囲、制限事項の詳細は[docs/web.md](https://github.com/Akito5928/BTE/blob/main/docs/web.md)にまとめています。

## おわりに

BTEは、ターミナルでもブラウザでもメディアを点字アートとして楽しめることを目指したプロジェクトです。興味があれば、ぜひ試してみてください。

- GitHub: https://github.com/Akito5928/BTE
- Web版: https://akito5928.github.io/BTE/

※この記事はQiita投稿前の下書きです。公開前にデモGIF、リンク、記事内容を確認してください。
