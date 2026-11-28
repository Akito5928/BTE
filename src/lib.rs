//! BTE (Braille Terminal Entertainment) library.
//!
//! The portable core (rendering, configuration types, still-image and GIF
//! decoding, ANSI / text / HTML export) is always available and builds for
//! WebAssembly. The `cli` feature (on by default) adds the terminal player:
//! command line, FFmpeg, audio output and terminal control.

#![forbid(unsafe_code)]

#[cfg(feature = "cli")]
pub mod app;
#[cfg(feature = "cli")]
pub mod cli;
#[cfg(feature = "cli")]
pub mod commands;
pub mod config;
#[cfg(feature = "cli")]
pub mod diagnostics;
pub mod error;
#[cfg(feature = "cli")]
pub mod logging;
pub mod media;
#[cfg(feature = "cli")]
pub mod player;
pub mod render;
pub mod terminal;
