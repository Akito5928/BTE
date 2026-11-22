//! BTE (Braille Terminal Entertainment) core library.
//!
//! Phase 1 provides the foundation only: CLI definition, error handling,
//! configuration, terminal size queries, Braille mask conversion and ANSI
//! True Color sequences. Media decoding and playback arrive in later phases.

#![forbid(unsafe_code)]

pub mod app;
pub mod cli;
pub mod commands;
pub mod config;
pub mod diagnostics;
pub mod error;
pub mod logging;
pub mod media;
pub mod player;
pub mod render;
pub mod terminal;
