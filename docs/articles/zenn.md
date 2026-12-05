---
title: "Rust製メディアプレイヤーBTEをWebAssemblyでブラウザに展開する"
emoji: "⠿"
type: "tech"
topics: ["rust", "webassembly", "wasm", "typescript"]
published: false
---

# はじめに

BTEは、画像・GIF・動画をUnicode点字のドット表現に変換するメディアプレイヤーです。ターミナル上で動作するRust製CLIとして開発し、その描画エンジンをブラウザでも利用できるようにWeb版を追加しました。

- Web: https://akito5928.github.io/BTE/
- Repository: https://github.com/Akito5928/BTE

## CLIからWebへ

Web版ではCLI全体をそのままWebAssemblyへ移すのではなく、再利用できる描画コアと、端末・OSに依存するプレイヤー部分を分離しています。bte crateではCLI固有機能をcli featureの内側に置き、CLI featureを無効にして描画コアをWebAssembly向けにビルドできる構成です。

## WebAssemblyとブラウザ側の役割

WebAssemblyアダプターはcrates/bte-wasm、ブラウザUIはTypeScriptで実装しています。描画処理はWeb Worker上で実行します。

画像・GIFは共有コアのデコード機能を利用できる形式では同じ処理を使います。一方、動画はブラウザのHTMLVideoElementで再生し、requestVideoFrameCallbackなどで提示フレームを受け取って描画コアへ渡します。音声やシークなどのメディア制御はブラウザ標準の仕組みに任せています。

## CLIとWebの描画結果をどう確認するか

実際のbte renderから生成した42件のGolden Fixtureを使い、CLIとWebの出力を比較しています。Node側のテストに加え、実ブラウザでのE2Eテストも用意しています。

## デモ

https://akito5928.github.io/BTE/

ここに実際のWeb版スクリーンショットを掲載する。

## おわりに

BTEでは、ターミナルとブラウザという異なる実行環境で、同じRust描画コアを活用する構成にしました。実装の詳細や制限事項、検証状況はdocs/web.mdにまとめています。

https://github.com/Akito5928/BTE/blob/main/docs/web.md
