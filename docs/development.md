# 開発ガイド

## 必要なもの

- Rust stable 1.85 以上（edition 2024）
- Linux: `libasound2-dev` と `pkg-config`
- 動画関連のテスト・実行: FFmpeg / FFprobe（無い場合、該当テストは自動的にスキップされます）

## よく使うコマンド

```bash
cargo build --release
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets
cargo bench
BTE_LOG=debug cargo run -- play assets/demo.mp4
```

## 機能追加の指針

- 設定項目を足す: `config.rs` に型と検証を追加し、`tests/config.rs` に追加。CLI からは `CommonArgs::overrides` で `Override` に変換します。
- レンダリングモードを足す: `render/<name>.rs` を作り、`render::render_dots` の `match` に追加します。共通のセル組み立ては `adaptive::build_frame` です。
- 新しい入力ソース: `player::source::FrameSource` を実装します。

## リリース手順

1. `Cargo.toml` の `version` と `CHANGELOG.md` を更新する
2. 検証コマンドを実行する（上記）
3. `Cargo.lock` を含めてコミットする
4. タグを付けて push する

```bash
git tag -a v1.0.0 -m "BTE 1.0.0"
git push origin main v1.0.0
```

`release.yml` が Linux / Windows / macOS（Intel・Apple Silicon）向けのバイナリをビルドし、GitHub Release に添付します。
Linux のバイナリは実行時に ALSA（`libasound.so.2`）を必要とします。
