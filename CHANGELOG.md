# Changelog

All notable changes to BTE are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/), and the project uses
[Semantic Versioning](https://semver.org/).

## [1.0.0] - 2026-11-22

First complete release.

### Added
- Still images: PNG, JPEG, WebP, BMP and the first frame of GIF; EXIF orientation,
  alpha compositing over a chosen background, `contain` / `cover` / `fill`, cell aspect
  correction, Lanczos3 / Triangle / Nearest resampling.
- GIF animation with exact frame delays, frame offsets, transparency, disposal methods
  and loop counts.
- Video and audio through external FFmpeg / FFprobe processes (MP4, WebM, MKV, MOV, AVI
  and anything else FFmpeg can decode), CFR and VFR timing from stream timestamps, rotation
  and sample-aspect-ratio handling.
- Audio output with the audio device as master clock, volume, mute and speed changes
  (0.25x to 2.0x), pause, seek and loop; falls back to a monotonic clock when no audio device
  is available (`--strict` turns that into an error).
- Render modes `adaptive`, `luminance`, `edge`, `solid`; `ordered` and `floyd-steinberg`
  dithering; contrast and brightness adjustment.
- True Color, 256-colour, 16-colour and monochrome output with automatic detection.
- Interactive playback: alternate screen, raw-mode key controls, status bar, live statistics,
  double-buffered differential rendering, bounded frame queues, frame skipping, FPS cap and
  debounced terminal-resize handling.
- Safe terminal restoration on normal exit, errors, Ctrl+C, SIGINT/SIGTERM and panics.
- `bte render`, `bte info`, `bte doctor`, `bte config`, standard input (`bte -`), TOML
  configuration with CLI > environment > file > defaults precedence.
- Tests (unit, integration, FFmpeg-backed, CLI), benchmarks, CI for Linux / Windows / macOS
  and a tag-triggered release workflow.

## Development history

- Phase 1: CLI, errors, configuration, terminal size, Braille masks, ANSI True Color.
- Phase 2: still images and the adaptive renderer.
- Phases 3-7: animation, video, audio, stabilisation, release preparation.
