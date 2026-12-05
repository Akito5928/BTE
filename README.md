<p align="center"><img src="assets/branding/logo.svg" alt="BTE" width="420"></p>
<h3 align="center">Turn media into colorful Braille.</h3>
<p align="center">A Braille-based media player for terminals and browsers.</p>
<p align="center"><a href="https://akito5928.github.io/BTE/">Try BTE Web</a> · <a href="https://github.com/Akito5928/BTE/releases">Download CLI</a> · <a href="README.ja.md">日本語</a></p>

---

## What is BTE?

BTE turns images, GIFs, and videos into colorful Braille art. It is available as a native command-line player and as a browser-based application.

```bash
bte video.mp4
```

## Highlights

- **Braille rendering** — Unicode Braille patterns with 2 × 4 dots per character in the terminal.
- **Color output** — True Color, 256-color, 16-color, and monochrome terminal modes.
- **Rendering modes** — Adaptive, Luminance, Edge, and Solid.
- **Dithering** — None, Ordered, and Floyd–Steinberg.
- **Media playback** — Still images, animated GIFs, and video.
- **Audio and timing** — CLI audio synchronization and presentation-timestamp-based video timing.
- **Browser version** — WebAssembly-powered rendering with browser-native video playback.
- **Export** — Copy Braille, ANSI-colored output, and download TXT or HTML from BTE Web.

## Demo

Try **[BTE Web](https://akito5928.github.io/BTE/)** in your browser.

<!-- Add genuine captures from the running applications. -->
| CLI | Web |
|---|---|
| ![CLI video rendering](assets/screenshots/cli-video.png) | ![BTE Web desktop](assets/screenshots/web-desktop.png) |

See [docs/web.md](docs/web.md) for architecture, limits, and verification details.

## CLI

Download the archive for your platform from [GitHub Releases](https://github.com/Akito5928/BTE/releases), extract it, and run the bte executable. No installer is required.

Requirements: an ANSI-capable terminal, a font supporting Unicode Braille, and FFmpeg plus FFprobe for CLI video playback.

### Quick start

```bash
bte image.png
bte animation.gif
bte video.mp4
bte render image.png
bte info video.mp4
bte doctor
```

### Playback controls

| Key | Action |
|---|---|
| Space | Pause / resume |
| ← / → | Seek backward / forward |
| [ / ] | Decrease / increase playback speed |
| f | Toggle fit mode |
| q | Quit |

## BTE Web

Open **[BTE Web](https://akito5928.github.io/BTE/)** to render media in your browser without installing the CLI. The Web application uses the Rust rendering core through WebAssembly. Video playback uses the browser's HTMLVideoElement and media clock. Files are processed locally in the browser and are not uploaded.

See [docs/web.md](docs/web.md) for detailed architecture, formats, limits, build instructions, and test coverage.

## Architecture

- **Rust** — Shared rendering and media-processing core.
- **WebAssembly** — Browser adapter around the Rust core.
- **TypeScript** — Browser UI and media controls.
- **Canvas** — Draws colored dots in the browser.

## Supported platforms

The CLI targets Windows, Linux, and macOS. Web video codec support depends on the browser.

## Build from source

Requirements: Rust stable 1.85 or later. Web development also requires Node.js/npm and the wasm32-unknown-unknown target.

```bash
cargo build --release
cargo test --all-targets
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
```

Web build instructions are in [docs/web.md](docs/web.md).

## Limitations

- CLI URL streaming is not supported.
- The CLI is a terminal application, not a GUI player.
- CLI video playback requires FFmpeg and FFprobe.
- BTE Web video formats depend on the browser's native decoder.

## License

MIT — see [LICENSE](LICENSE).
