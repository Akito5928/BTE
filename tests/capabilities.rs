use std::collections::HashMap;

use bte::config::store::ConfigStore;
use bte::config::{ColorMode, Config};
use bte::diagnostics::{Status, format_report, run_checks};
use bte::render::color::ColorDepth;
use bte::terminal::capabilities::{TerminalCapabilities, resolve_color_depth};
use bte::terminal::status::{StatusInfo, draw_line, fit_width, format_time, status_text};
use bte::terminal::{CanvasSize, TerminalSize};
use tempfile::TempDir;

fn caps(vars: &[(&str, &str)], tty: bool) -> TerminalCapabilities {
    let map: HashMap<String, String> = vars
        .iter()
        .map(|(k, v)| ((*k).into(), (*v).into()))
        .collect();
    TerminalCapabilities::from_env(&|k| map.get(k).cloned(), tty)
}

#[test]
fn colour_depth_detection_follows_the_priority_order() {
    assert_eq!(
        caps(&[("COLORTERM", "truecolor")], true).color,
        ColorDepth::TrueColor
    );
    assert_eq!(
        caps(&[("COLORTERM", "24bit"), ("TERM", "xterm")], true).color,
        ColorDepth::TrueColor
    );
    assert_eq!(
        caps(&[("WT_SESSION", "abc")], true).color,
        ColorDepth::TrueColor
    );
    assert_eq!(
        caps(&[("TERM", "xterm-direct")], true).color,
        ColorDepth::TrueColor
    );
    assert_eq!(
        caps(&[("TERM", "xterm-256color")], true).color,
        ColorDepth::Ansi256
    );
    assert_eq!(caps(&[("TERM", "linux")], true).color, ColorDepth::Ansi16);
    assert_eq!(caps(&[("TERM", "dumb")], true).color, ColorDepth::Mono);
    assert_eq!(
        caps(&[("NO_COLOR", "1"), ("COLORTERM", "truecolor")], true).color,
        ColorDepth::Mono
    );
}

#[test]
fn undetermined_terminals_default_to_256_colours() {
    let c = caps(&[], true);
    assert_eq!(c.color, ColorDepth::Ansi256);
    assert!(!c.color_certain);
    assert_eq!(caps(&[("TERM", "xterm")], true).color, ColorDepth::Ansi256);
    assert!(caps(&[("COLORTERM", "truecolor")], true).color_certain);
}

#[test]
fn utf8_is_read_from_the_locale() {
    assert_eq!(caps(&[("LANG", "en_US.UTF-8")], true).utf8, Some(true));
    assert_eq!(caps(&[("LC_ALL", "ja_JP.utf8")], true).utf8, Some(true));
    assert_eq!(caps(&[("LANG", "C")], true).utf8, Some(false));
    assert_eq!(
        caps(&[("LC_ALL", "C"), ("LANG", "en_US.UTF-8")], true).utf8,
        Some(false),
        "LC_ALL wins"
    );
    assert_eq!(caps(&[], true).utf8, None);
}

#[test]
fn configured_colour_mode_overrides_detection() {
    let c = caps(&[("TERM", "linux")], true);
    assert_eq!(resolve_color_depth(ColorMode::Auto, &c), ColorDepth::Ansi16);
    assert_eq!(
        resolve_color_depth(ColorMode::TrueColor, &c),
        ColorDepth::TrueColor
    );
    assert_eq!(
        resolve_color_depth(ColorMode::Ansi256, &c),
        ColorDepth::Ansi256
    );
    assert_eq!(
        resolve_color_depth(ColorMode::Ansi16, &c),
        ColorDepth::Ansi16
    );
    assert_eq!(resolve_color_depth(ColorMode::Mono, &c), ColorDepth::Mono);
}

#[test]
fn piped_output_gets_true_colour_unless_colour_is_off() {
    let piped = caps(&[("TERM", "xterm-256color")], false);
    assert_eq!(
        resolve_color_depth(ColorMode::Auto, &piped),
        ColorDepth::TrueColor
    );
    let no_color = caps(&[("NO_COLOR", "1")], false);
    assert_eq!(
        resolve_color_depth(ColorMode::Auto, &no_color),
        ColorDepth::Mono
    );
}

#[test]
fn canvas_layout_with_status_row() {
    let l = TerminalSize {
        cols: 120,
        rows: 30,
    }
    .layout(1);
    assert_eq!(
        l.canvas,
        CanvasSize {
            cols: 120,
            rows: 29
        }
    );
}

#[test]
fn time_formatting() {
    assert_eq!(format_time(Some(0.0)), "00:00");
    assert_eq!(format_time(Some(84.9)), "01:24");
    assert_eq!(format_time(Some(272.0)), "04:32");
    assert_eq!(format_time(Some(3723.0)), "1:02:03");
    assert_eq!(format_time(None), "--:--");
    assert_eq!(format_time(Some(f64::NAN)), "--:--");
    assert_eq!(format_time(Some(-1.0)), "--:--");
}

fn info() -> StatusInfo {
    StatusInfo {
        paused: false,
        position: 84.0,
        duration: Some(272.0),
        fps: 29.97,
        speed: 1.0,
        volume: 0.8,
        muted: false,
        canvas: (120, 29),
        color: ColorDepth::TrueColor,
        looping: false,
    }
}

#[test]
fn status_text_matches_the_documented_layout() {
    assert_eq!(
        status_text(&info()),
        "> 01:24 / 04:32  29.97 FPS  1.00x  VOL 80%  120x29  TRUECOLOR"
    );
    let mut i = info();
    i.paused = true;
    i.muted = true;
    i.looping = true;
    i.duration = None;
    i.color = ColorDepth::Ansi256;
    let t = status_text(&i);
    assert!(t.starts_with("|| 01:24 / --:--"), "{t}");
    assert!(t.contains("MUTE") && t.ends_with("256  LOOP"), "{t}");
}

#[test]
fn lines_are_fitted_to_the_terminal_width() {
    assert_eq!(fit_width("abc", 6), "abc   ");
    assert_eq!(fit_width("abcdef", 3), "abc");
    assert_eq!(
        fit_width("日本語", 5),
        "日本 ",
        "wide characters count as two columns"
    );
    assert_eq!(fit_width("", 0), "");
    let line = draw_line("hi", 23, 10);
    assert_eq!(line, "\x1b[24;1H\x1b[7mhi        \x1b[0m");
}

#[test]
fn doctor_reports_every_item_with_honest_labels() {
    let dir = TempDir::new().unwrap();
    let store = ConfigStore::new(dir.path().join("bte/config.toml"));
    let checks = run_checks(
        &caps(&[("TERM", "xterm-256color"), ("LANG", "en_US.UTF-8")], true),
        Some(&store),
    );
    let get = |name: &str| {
        checks
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("missing {name}"))
    };
    assert_eq!(
        get("Braille glyphs").status,
        Status::Unverified,
        "font support cannot be detected"
    );
    assert_eq!(get("UTF-8").status, Status::Estimated);
    assert_eq!(get("True Color").status, Status::Unverified);
    assert_eq!(get("256 colours").status, Status::Estimated);
    assert_eq!(get("ANSI escape codes").status, Status::Estimated);
    assert_eq!(get("Config file").status, Status::Ok);
    assert!(get("Config file").detail.contains("not created yet"));
    for name in ["Terminal size", "FFmpeg", "FFprobe", "Audio output"] {
        get(name);
    }
    let report = format_report(&checks);
    assert!(report.contains("[unverified]") && report.contains("⠁⠃⠇⡇⣇⣿"));
}

#[test]
fn doctor_flags_a_broken_config_file_without_touching_it() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("bte/config.toml");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "render = [").unwrap();
    let checks = run_checks(&caps(&[], false), Some(&ConfigStore::new(&file)));
    let c = checks.iter().find(|c| c.name == "Config file").unwrap();
    assert_eq!(c.status, Status::Failed);
    assert!(c.detail.contains("config.toml"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "render = [");
    let _ = Config::default();
}

#[test]
fn doctor_explains_how_to_install_ffmpeg_when_it_is_missing() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join("bte/config.toml");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "[ffmpeg]\npath = \"/no/such/ffmpeg\"\n").unwrap();
    let checks = run_checks(&caps(&[], false), Some(&ConfigStore::new(&file)));
    let f = checks.iter().find(|c| c.name == "FFmpeg").unwrap();
    assert_eq!(f.status, Status::Failed);
    let help = checks
        .iter()
        .find(|c| c.name == "FFmpeg install help")
        .unwrap();
    assert!(help.detail.contains("Install FFmpeg"));
}
