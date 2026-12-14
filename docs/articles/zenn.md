---
title: "Rust製メディアプレイヤーBTEをWebAssemblyでブラウザに展開する"
emoji: "⠿"
type: "tech"
topics: ["rust", "webassembly", "wasm", "typescript"]
published: false
---

# はじめに

BTE（Braille Terminal Explorer）は、画像・GIF・動画をUnicode点字のドット表現に変換するメディアプレイヤーです。最初はターミナル上で動作するRust製CLIとして開発し、その描画エンジンをブラウザでも利用できるようにWeb版を追加しました。

- Web: https://akito5928.github.io/BTE/
- Repository: https://github.com/Akito5928/BTE

CLIとWebは別々の描画処理を持つのではなく、できるだけ同じRustコアを利用する方針にしています。

## BTEのデモ

![BTE CLI demo](https://raw.githubusercontent.com/Akito5928/BTE/main/assets/demo.gif)

## CLIからWebへ：最初に分離したもの

CLI全体をそのままWebAssemblyへ移すのではなく、再利用できる描画コアと、端末・OSに依存するプレイヤー部分を分離しました。

`bte` crateではCLI固有機能を`cli` featureの内側に置いています。これにより、通常のCLIビルドでは従来の機能を利用しつつ、`cli` featureを無効にした構成では描画コアを`wasm32-unknown-unknown`向けにビルドできます。

この分離が、CLIとWebで描画ロジックを共有するための土台になっています。

## WebAssemblyとブラウザ側の役割

WebAssemblyアダプターは`crates/bte-wasm`、ブラウザUIはTypeScriptで実装しています。描画処理はWeb Worker上で実行し、UIスレッドが重いレンダリングで塞がれにくい構成にしました。

画像やGIFは、共有コアが対応する形式であれば同じデコード・描画経路を利用します。コアが直接扱わない画像形式は、ブラウザの`createImageBitmap`でデコードした後、描画コアへ渡します。

動画は少し異なります。動画そのものをWebAssembly側でデコードするのではなく、ブラウザの`HTMLVideoElement`で再生します。`requestVideoFrameCallback`（利用できない場合は`requestAnimationFrame`）で提示フレームを受け取り、Rustコアが計算した配置に合わせてブラウザ側で小さなフレームへスケーリングし、その画像をWebAssemblyへ渡して描画します。

音声、シーク、再生速度、ループ、音量などはブラウザ標準のメディア機能に任せています。これにより、動画と音声の同期をブラウザのメディアクロックに委ねられます。

## CLIとWebの描画結果をどう確認するか

共有コアを使っていても、CLIとWebの接続部分に差があれば出力がずれる可能性があります。そこで、実際の`bte render`から生成した42件のGolden Fixtureを用意し、WebAssembly側の出力とCLI側の出力をバイト単位で比較しています。

検証はNode上のテストに加え、実ブラウザでのE2Eテストでも行います。詳細な対象範囲と未検証項目はリポジトリの[docs/web.md](https://github.com/Akito5928/BTE/blob/main/docs/web.md)に記載しています。

## Web版の特徴と制限

Web版では、画像・GIF・動画の表示に加えて、描画モード、ディザリング、明るさ・コントラストなどを調整できます。点字テキストやANSIカラー付き出力のコピー、TXT・HTMLのダウンロードにも対応しています。

一方、動画のデコードはブラウザに任せているため、再生できる動画形式はブラウザの対応状況に依存します。BTE Webが動画を独自にデコードしたり、FFmpegを同梱したりする構成ではありません。また、ファイルはブラウザ内で処理し、サーバーへアップロードしません。

## おわりに

BTEでは、ターミナルとブラウザという異なる実行環境で、同じRust描画コアを活用する構成にしました。CLI側の既存機能を保ちながらWebへ展開するには、描画処理と環境依存の処理を早い段階で分けることが重要でした。

- Web: https://akito5928.github.io/BTE/
- GitHub: https://github.com/Akito5928/BTE
- Web版の設計・制限・検証: https://github.com/Akito5928/BTE/blob/main/docs/web.md

※この記事は投稿前の下書きです。公開前に、利用するスクリーンショットやGIF、各リンクの表示を確認してください。
