# BTE

**Turn your terminal into a media player.**

BTE is a cross-platform terminal media player written in Rust. It renders images, GIFs, and videos directly in your terminal using Unicode Braille characters and ANSI colors.

Play your media in a completely different way — right inside your terminal.

```bash
bte badapple.mp4
```

## Features

- **Braille rendering** — Uses Unicode Braille patterns for high-density terminal graphics (2×4 dots per character).
- **True Color support** — 24-bit ANSI color output, with support for 256-color, 16-color, and monochrome modes.
- **Multiple rendering modes** — Adaptive, luminance, edge detection, and solid rendering.
- **Dithering** — Ordered and Floyd–Steinberg dithering options.
- **Video playback** — Decodes video through FFmpeg.
- **GIF playback** — Supports animated GIFs.
- **Audio playback** — Plays audio alongside video.
- **Audio synchronization** — Uses the audio playback clock to synchronize video.
- **Variable frame rate support** — Uses presentation timestamps (PTS) for video timing.
- **Playback controls** — Pause, seek, adjust playback speed, loop, and more.
- **Efficient rendering** — Frame skipping and differential terminal updates.
- **Terminal restoration** — Restores terminal state when playback exits.
- **BTE Web** — The same rendering engine, compiled to WebAssembly, runs in the browser (see [BTE Web](#bte-web)).

## Installation

Download the latest release for your platform from:

**[GitHub Releases](https://github.com/Akito5928/BTE/releases)**

Extract the archive and run the `bte` executable.

No installation wizard is required.

### Requirements

- A terminal emulator with ANSI escape sequence support.
- A font that supports Unicode Braille characters.
- FFmpeg and FFprobe for video playback.

BTE does not require FFmpeg to be added to your system `PATH`. You can specify the executable directly.

For video playback, BTE uses both `ffmpeg` and `ffprobe`. Keep them in the same directory.

> For best results, use a modern terminal emulator such as Windows Terminal.

## Quick Start

### Play media

```bash
# Play an image
bte image.png

# Play an animated GIF
bte animation.gif

# Play a video
bte video.mp4

# Explicit play command
bte play video.mp4
```

### Render a still image

```bash
bte render image.png
```

### Inspect media information

```bash
bte info video.mp4
```

### Check your environment

```bash
bte doctor
```

### Configure FFmpeg

If FFmpeg is not available in your `PATH`, specify its location:

```bash
bte --ffmpeg /path/to/ffmpeg video.mp4
```

On Windows, for example:

```powershell
bte --ffmpeg "C:\ffmpeg\bin\ffmpeg.exe" video.mp4
```

The corresponding `ffprobe.exe` must be in the same directory.

You can also save the path in BTE's configuration:

```bash
bte config set ffmpeg.path "/path/to/ffmpeg"
```

## Rendering Modes

BTE provides four rendering modes.

| Mode | Description |
|---|---|
| `adaptive` | Locally adapts brightness thresholds to preserve details. Default mode. |
| `luminance` | Determines dot visibility using brightness. |
| `edge` | Emphasizes outlines using edge detection. |
| `solid` | Represents brightness through dot density. |

Choose a rendering mode with `--render`:

```bash
bte render image.png --render adaptive
bte render image.png --render luminance
bte render image.png --render edge
bte render image.png --render solid
```

### Dithering

BTE also supports several dithering modes.

| Mode | Description |
|---|---|
| `none` | No dithering. |
| `ordered` | Ordered dithering using a Bayer matrix. |
| `floyd-steinberg` | Error-diffusion dithering. |

Example:

```bash
bte render image.png --dither ordered
bte render image.png --dither floyd-steinberg
```

Dithering can introduce flickering during video playback, so experiment with the settings to find what works best for your media.

## Playback Controls

During interactive playback:

| Key | Action |
|---|---|
| `Space` | Pause / Resume |
| `←` / `→` | Seek backward / forward |
| `[` / `]` | Decrease / increase playback speed |
| `f` | Toggle fit mode |
| `q` | Quit |

`Ctrl+C` can also be used to terminate playback.

## Commands

| Command | Description |
|---|---|
| `bte <file>` | Automatically open and play media |
| `bte play <file>` | Play media |
| `bte render <file>` | Render a still image or a video frame |
| `bte info <file>` | Display media information |
| `bte doctor` | Diagnose the terminal and environment |
| `bte config` | Manage configuration |

For the complete list of options:

```bash
bte --help
bte play --help
bte render --help
```

## Configuration

BTE supports persistent configuration.

On Windows, the configuration file is located at:

```text
%APPDATA%\bte\config.toml
```

Configuration values can be managed through the `config` command.

```bash
bte config set <key> <value>
bte config get <key>
bte config reset
```

Command-line options take priority over environment variables, which take priority over configuration file values.

## BTE Web

BTE also runs in the browser. Open an image, GIF, or video and it is shown as colored Braille art — everything happens on your machine, nothing is uploaded.

- **Same renderer as the CLI.** The web app calls the existing Rust rendering code through WebAssembly (`crates/bte-wasm`), and its output is byte-for-byte identical to `bte render` (checked by golden tests and in a real browser).
- **Images, GIFs, videos.** PNG, JPEG, WebP, BMP, GIF (frame timing, transparency, disposal, loops), and any video the browser can play, with audio, seeking, speed, loop, volume, and mute.
- **All render modes.** Adaptive, Luminance, Edge, Solid; None / Ordered / Floyd–Steinberg dithering; brightness, contrast, threshold, columns × rows, fit, and more, updated live.
- **Copy and export.** Copy Braille, Copy with color (ANSI escape codes), Download TXT, Download HTML — always the frame you see.
- **Responsive.** Rendering runs in a Web Worker; dark UI that works on desktop and mobile.

Build and run locally:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version <version in Cargo.lock> --locked
bash scripts/build-wasm.sh          # builds the WebAssembly module
cd web && npm ci && npm run dev     # http://localhost:5173
```

The site is published with GitHub Pages by `.github/workflows/web.yml` (Settings → Pages → Source: GitHub Actions). Details, limits, and the verification status are in [docs/web.md](docs/web.md).

The command-line player is unchanged: the `bte` crate keeps everything terminal-specific behind its default `cli` feature, which is what lets the same crate compile for WebAssembly.

## Building from Source

BTE is written in Rust and uses the 2024 edition.

Requirements:

- Rust stable 1.85 or later
- FFmpeg (for video-related testing and playback)

Build:

```bash
cargo build --release
```

Run tests:

```bash
cargo test --all-targets
```

Run formatting and lint checks:

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
```

## Supported Platforms

BTE is designed for:

- Windows
- Linux
- macOS

Terminal capabilities and media playback behavior may vary depending on the operating system, terminal emulator, audio device, and FFmpeg version.

## Limitations

- URL streaming is not supported.
- Recording terminal output is not supported.
- BTE is a terminal application, not a GUI media player.
- Standard input is buffered before playback rather than streamed directly.
- Video playback requires FFmpeg and FFprobe (BTE Web uses the browser's own video decoder instead).

## License

BTE is licensed under the MIT License. See [LICENSE](LICENSE) for details.

---

**BTE — Media playback, reimagined for the terminal.**