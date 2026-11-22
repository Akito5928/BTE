use std::path::PathBuf;
use std::process::{Command, Output};

use bte::cli::{Cli, Command as Cmd};
use bte::logging::filter_from_spec;
use clap::Parser;
use tempfile::TempDir;

fn bte() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_bte"));
    cmd.env_remove("BTE_LOG");
    cmd
}

fn code(out: &Output) -> i32 {
    out.status.code().expect("process exited normally")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn temp_file(name: &str) -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, b"x").unwrap();
    (dir, path)
}

#[test]
fn help_succeeds_and_lists_commands() {
    let out = bte().arg("--help").output().unwrap();
    assert_eq!(code(&out), 0);
    let stdout = text(&out.stdout);
    for word in ["play", "render", "info", "doctor", "config", "<INPUT>"] {
        assert!(stdout.contains(word), "help is missing {word}:\n{stdout}");
    }
}

#[test]
fn version_succeeds() {
    let out = bte().arg("--version").output().unwrap();
    assert_eq!(code(&out), 0);
    assert!(text(&out.stdout).contains("1.0.0"));
}

#[test]
fn no_arguments_shows_help_with_cli_error_code() {
    let out = bte().output().unwrap();
    assert_eq!(code(&out), 2);
}

#[test]
fn unknown_option_is_a_cli_error() {
    let out = bte().arg("--definitely-not-an-option").output().unwrap();
    assert_eq!(code(&out), 2);
    assert!(text(&out.stderr).contains("--definitely-not-an-option"));
    assert!(out.stdout.is_empty());
}

#[test]
fn missing_subcommand_argument_is_a_cli_error() {
    for args in [
        &["play"][..],
        &["render"],
        &["info"],
        &["config", "get"],
        &["config", "set", "a"],
    ] {
        let out = bte().args(args).output().unwrap();
        assert_eq!(code(&out), 2, "{args:?}");
    }
}

#[test]
fn missing_input_file_exits_with_input_error() {
    for args in [
        &["play", "no-such-file.mp4"][..],
        &["no-such-file.mp4"],
        &["render", "no-such-file.png"],
        &["info", "no-such-file.png"],
    ] {
        let out = bte().args(args).output().unwrap();
        assert_eq!(code(&out), 3, "{args:?}");
        assert!(text(&out.stderr).contains("no-such-file"), "{args:?}");
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn directory_input_is_an_input_error() {
    let dir = TempDir::new().unwrap();
    let out = bte().arg(dir.path()).output().unwrap();
    assert_eq!(code(&out), 3);
}

#[test]
fn non_media_input_is_rejected() {
    let (_dir, path) = temp_file("my movie (1).mp4"); // space in the path
    for args in [vec!["play"], vec!["render"], vec![]] {
        let out = bte().args(&args).arg(&path).output().unwrap();
        // 4 = FFprobe rejected the file; 5 = FFmpeg is not installed here.
        assert!(
            [4, 5].contains(&code(&out)),
            "{args:?}: {}",
            text(&out.stderr)
        );
        assert!(out.stdout.is_empty(), "{args:?}");
    }
}

#[test]
fn info_describes_an_image() {
    let dir = TempDir::new().unwrap();
    let png = write_test_png(&dir, "info.png");
    let out = bte().arg("info").arg(&png).output().unwrap();
    assert_eq!(code(&out), 0, "{}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("Type:      image"), "{stdout}");
    assert!(stdout.contains("40x20"), "{stdout}");
}

/// A 40x20 image: red/green gradient with a transparent right half.
fn write_test_png(dir: &TempDir, name: &str) -> PathBuf {
    let img = image::RgbaImage::from_fn(40, 20, |x, y| {
        let alpha = if x < 20 { 255 } else { 0 };
        image::Rgba([(x * 6) as u8, (y * 12) as u8, 80, alpha])
    });
    let path = dir.path().join(name);
    img.save(&path).unwrap();
    path
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for n in chars.by_ref() {
                if n == 'm' {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn render_and_play_draw_a_png_with_braille_and_true_color() {
    let dir = TempDir::new().unwrap();
    let png = write_test_png(&dir, "pic with space.png");
    for cmd in ["render", "play"] {
        let out = bte()
            .args([cmd, "--width", "20", "--height", "6"])
            .arg(&png)
            .output()
            .unwrap();
        assert_eq!(code(&out), 0, "{cmd}: {}", text(&out.stderr));
        assert!(out.stderr.is_empty(), "{cmd}: {}", text(&out.stderr));
        let stdout = text(&out.stdout);
        assert!(stdout.contains("\x1b[38;2;"), "{cmd}: true colour expected");
        assert!(stdout.contains("\x1b[0m"));
        let plain = strip_ansi(&stdout);
        assert!(
            plain
                .chars()
                .any(|c| ('\u{2801}'..='\u{28FF}').contains(&c))
        );
        let lines = plain.lines().count();
        assert!((1..=6).contains(&lines), "{cmd}: {lines} lines");
        assert!(plain.lines().all(|l| l.chars().count() <= 20));
    }
}

#[test]
fn shorthand_draws_an_image_like_play() {
    let dir = TempDir::new().unwrap();
    let png = write_test_png(&dir, "p.png");
    let a = bte()
        .args(["--width", "16", "--height", "5"])
        .arg(&png)
        .output()
        .unwrap();
    let b = bte()
        .args(["play", "--width", "16", "--height", "5"])
        .arg(&png)
        .output()
        .unwrap();
    assert_eq!(code(&a), 0, "{}", text(&a.stderr));
    assert_eq!(a.stdout, b.stdout);
    let c = bte()
        .arg(&png)
        .args(["--width", "16", "--height", "5"])
        .output()
        .unwrap();
    assert_eq!(a.stdout, c.stdout);
}

#[test]
fn transparent_area_renders_as_background_and_option_changes_output() {
    let dir = TempDir::new().unwrap();
    let png = write_test_png(&dir, "t.png");
    let args = ["render", "--width", "20", "--height", "5", "--fit", "fill"];
    let black = bte().args(args).arg(&png).output().unwrap();
    let white = bte()
        .args(args)
        .args(["--background", "#ffffff"])
        .arg(&png)
        .output()
        .unwrap();
    assert_eq!(code(&black), 0);
    assert_eq!(code(&white), 0);
    assert_ne!(
        black.stdout, white.stdout,
        "white background lights the transparent half"
    );
    // With a black background the right half of every row is blank.
    for line in strip_ansi(&text(&black.stdout)).lines() {
        assert!(
            line.chars().count() <= 11,
            "right half should be blank: {line:?}"
        );
    }
}

#[test]
fn width_and_fit_options_are_applied() {
    let dir = TempDir::new().unwrap();
    let png = write_test_png(&dir, "w.png");
    let cols = |extra: &[&str]| -> usize {
        let out = bte()
            .args(["render", "--height", "10"])
            .args(extra)
            .arg(&png)
            .output()
            .unwrap();
        assert_eq!(code(&out), 0, "{}", text(&out.stderr));
        strip_ansi(&text(&out.stdout))
            .lines()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0)
    };
    let narrow = cols(&["--width", "10", "--fit", "fill"]);
    let wide = cols(&["--width", "30", "--fit", "fill"]);
    assert!(
        narrow <= 10 && wide <= 30 && wide > narrow,
        "{narrow} {wide}"
    );
    assert_eq!(cols(&["--width", "30", "--stretch"]), wide);
}

#[test]
fn invalid_option_values_are_cli_errors() {
    let dir = TempDir::new().unwrap();
    let png = write_test_png(&dir, "i.png");
    for extra in [
        vec!["--fit", "sideways"],
        vec!["--threshold", "2"],
        vec!["--threshold", "abc"],
        vec!["--cell-aspect", "0"],
        vec!["--scale-filter", "magic"],
        vec!["--background", "notacolor"],
        vec!["--width", "0"],
        vec!["--width", "100000"],
        vec!["--fit", "fill", "--stretch"],
        vec!["--contrast", "9"],
        vec!["--brightness", "-3"],
        vec!["--fps", "0"],
        vec!["--render", "nope"],
        vec!["--dither", "nope"],
        vec!["--color", "8"],
        vec!["--quiet", "--verbose"],
        vec!["--time", "abc"],
    ] {
        let out = bte().arg("render").args(&extra).arg(&png).output().unwrap();
        assert_eq!(code(&out), 2, "{extra:?}: {}", text(&out.stderr));
        assert!(out.stdout.is_empty(), "{extra:?}");
    }
}

#[test]
fn corrupt_image_exits_with_decode_error() {
    let dir = TempDir::new().unwrap();
    let png = write_test_png(&dir, "c.png");
    let bytes = std::fs::read(&png).unwrap();
    let broken = dir.path().join("broken.png");
    std::fs::write(&broken, &bytes[..bytes.len() / 2]).unwrap();
    let out = bte().arg("render").arg(&broken).output().unwrap();
    assert_eq!(code(&out), 6, "{}", text(&out.stderr));
    assert!(out.stdout.is_empty());
}

#[test]
fn render_modes_dither_and_colour_depths_all_work() {
    let dir = TempDir::new().unwrap();
    let png = write_test_png(&dir, "m.png");
    let base = ["render", "--width", "20", "--height", "5", "--fit", "fill"];
    let mut outputs = Vec::new();
    for extra in [
        vec!["--render", "adaptive"],
        vec!["--render", "luminance"],
        vec!["--render", "edge"],
        vec!["--render", "solid"],
        vec!["--dither", "ordered"],
        vec!["--dither", "floyd-steinberg"],
        vec!["--contrast", "2", "--brightness", "0.2"],
    ] {
        let out = bte().args(base).args(&extra).arg(&png).output().unwrap();
        assert_eq!(code(&out), 0, "{extra:?}: {}", text(&out.stderr));
        assert!(!out.stdout.is_empty(), "{extra:?}");
        outputs.push(out.stdout);
    }
    let distinct: std::collections::HashSet<_> = outputs.iter().collect();
    assert!(
        distinct.len() >= 6,
        "modes should produce different pictures"
    );

    let depth = |c: &[&str]| text(&bte().args(base).args(c).arg(&png).output().unwrap().stdout);
    assert!(depth(&["--color", "truecolor"]).contains("38;2;"));
    assert!(depth(&["--color", "256"]).contains("38;5;"));
    let c16 = depth(&["--color", "16"]);
    assert!(!c16.contains("38;2;") && !c16.contains("38;5;") && c16.contains("\x1b["));
    for mono in [depth(&["--color", "mono"]), depth(&["--no-color"])] {
        assert!(!mono.contains('\x1b'), "mono output has escape codes");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn config_file_render_settings_are_used() {
    let dir = TempDir::new().unwrap();
    let png = write_test_png(&dir, "u.png");
    let xdg = TempDir::new().unwrap();
    let file = xdg.path().join("bte/config.toml");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "[render]\ncolor = \"mono\"\nmode = \"edge\"\n").unwrap();
    let out = bte()
        .env("XDG_CONFIG_HOME", xdg.path())
        .arg("render")
        .arg(&png)
        .output()
        .unwrap();
    assert_eq!(code(&out), 0, "{}", text(&out.stderr));
    assert!(!text(&out.stdout).contains('\x1b'));
    // The command line wins over the file.
    let out = bte()
        .env("XDG_CONFIG_HOME", xdg.path())
        .args(["render", "--color", "truecolor"])
        .arg(&png)
        .output()
        .unwrap();
    assert!(text(&out.stdout).contains("38;2;"));
}

fn run_with_stdin(args: &[&str], input: &[u8]) -> Output {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = bte()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The child may exit before reading everything; ignore EPIPE.
    let _ = child.stdin.take().unwrap().write_all(input);
    child.wait_with_output().unwrap()
}

#[test]
fn stdin_image_is_rendered() {
    let dir = TempDir::new().unwrap();
    let png = write_test_png(&dir, "in.png");
    let bytes = std::fs::read(png).unwrap();
    let out = run_with_stdin(&["render", "-", "--width", "20", "--height", "5"], &bytes);
    assert_eq!(code(&out), 0, "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("\x1b[38;2;"));
    let out = run_with_stdin(&["-", "--width", "20", "--height", "5"], &bytes);
    assert_eq!(code(&out), 0, "{}", text(&out.stderr));
}

#[test]
fn empty_stdin_is_an_input_error() {
    let out = run_with_stdin(&["render", "-"], b"");
    assert_eq!(code(&out), 3, "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("empty"));
}

#[test]
fn doctor_prints_a_report_and_succeeds() {
    let out = bte().arg("doctor").output().unwrap();
    assert_eq!(code(&out), 0);
    let stdout = text(&out.stdout);
    for word in [
        "UTF-8",
        "Braille",
        "True Color",
        "256 colours",
        "Terminal size",
        "FFmpeg",
        "FFprobe",
        "Audio output",
        "Config file",
    ] {
        assert!(stdout.contains(word), "missing {word}:\n{stdout}");
    }
}

#[test]
fn logs_go_to_stderr_and_not_stdout() {
    let out = bte()
        .env("BTE_LOG", "debug")
        .args(["play", "no-such-file.mp4"])
        .output()
        .unwrap();
    assert_eq!(code(&out), 3);
    assert!(text(&out.stderr).contains("DEBUG"));
    assert!(out.stdout.is_empty());
}

#[test]
fn default_log_level_is_quiet() {
    let out = bte().args(["play", "no-such-file.mp4"]).output().unwrap();
    assert!(!text(&out.stderr).contains("DEBUG"));
}

#[test]
fn invalid_log_spec_warns_but_does_not_fail() {
    assert!(filter_from_spec(Some("==bad")).is_err());
    for level in ["error", "warn", "info", "debug", "trace"] {
        filter_from_spec(Some(level)).unwrap_or_else(|e| panic!("{level}: {e}"));
    }
    assert!(filter_from_spec(None).is_ok());
    assert!(filter_from_spec(Some("")).is_ok());
}

#[test]
fn shorthand_parses_as_play() {
    let cli = Cli::try_parse_from(["bte", "movie.mp4"]).unwrap();
    match cli.into_command().unwrap() {
        Cmd::Play(args) => assert_eq!(args.input, PathBuf::from("movie.mp4")),
        other => panic!("expected play, got {other:?}"),
    }
    let cli = Cli::try_parse_from(["bte", "-"]).unwrap();
    assert!(matches!(cli.into_command().unwrap(), Cmd::Play(a) if a.input.as_os_str() == "-"));
}

#[test]
fn explicit_play_and_shorthand_are_equivalent() {
    let a = Cli::try_parse_from(["bte", "movie.mp4"])
        .unwrap()
        .into_command()
        .unwrap();
    let b = Cli::try_parse_from(["bte", "play", "movie.mp4"])
        .unwrap()
        .into_command()
        .unwrap();
    assert_eq!(format!("{a:?}"), format!("{b:?}"));
}

#[test]
fn windows_style_and_spaced_paths_are_preserved() {
    for p in [
        r"C:\Users\Some One\Videos\clip 1.mp4",
        "dir with spaces/clip.gif",
        "日本語/動画.mp4",
    ] {
        let cmd = Cli::try_parse_from(["bte", "play", p])
            .unwrap()
            .into_command()
            .unwrap();
        match cmd {
            Cmd::Play(args) => assert_eq!(args.input, PathBuf::from(p)),
            other => panic!("expected play, got {other:?}"),
        }
    }
}

#[test]
fn subcommands_parse() {
    let parse = |args: &[&str]| {
        let mut v = vec!["bte"];
        v.extend_from_slice(args);
        Cli::try_parse_from(v).unwrap().into_command().unwrap()
    };
    assert!(matches!(parse(&["render", "a.png"]), Cmd::Render(_)));
    assert!(matches!(parse(&["info", "a.png"]), Cmd::Info(_)));
    assert!(matches!(parse(&["doctor"]), Cmd::Doctor));
    assert!(matches!(parse(&["config", "show"]), Cmd::Config { .. }));
    assert!(matches!(
        parse(&["config", "get", "render.mode"]),
        Cmd::Config { .. }
    ));
    assert!(matches!(
        parse(&["config", "set", "render.threshold", "-0.5"]),
        Cmd::Config { .. }
    ));
    assert!(matches!(parse(&["config", "reset"]), Cmd::Config { .. }));
}

/// Runs the real binary against a throw-away config directory. `directories`
/// honours `XDG_CONFIG_HOME` on Linux only, so this stays Linux-gated to make
/// sure tests never touch the real user configuration on other systems.
#[cfg(target_os = "linux")]
mod linux_config {
    use super::*;

    fn run(xdg: &TempDir, args: &[&str]) -> Output {
        bte()
            .env("XDG_CONFIG_HOME", xdg.path())
            .args(args)
            .output()
            .unwrap()
    }

    #[test]
    fn config_lifecycle_uses_xdg_config_home() {
        let xdg = TempDir::new().unwrap();

        let out = run(&xdg, &["config", "get", "render.mode"]);
        assert_eq!(code(&out), 0);
        assert_eq!(text(&out.stdout), "adaptive\n");
        assert!(
            !xdg.path().join("bte").exists(),
            "reading must not create files"
        );

        let out = run(&xdg, &["config", "set", "render.mode", "edge"]);
        assert_eq!(code(&out), 0, "{}", text(&out.stderr));
        assert!(xdg.path().join("bte/config.toml").is_file());

        let out = run(&xdg, &["config", "get", "render.mode"]);
        assert_eq!(text(&out.stdout), "edge\n");

        let out = run(&xdg, &["config", "show"]);
        assert_eq!(code(&out), 0);
        assert!(text(&out.stdout).contains("mode = \"edge\""));

        let out = run(&xdg, &["config", "set", "render.threshold", "9"]);
        assert_eq!(code(&out), 9);

        let out = run(&xdg, &["config", "reset"]);
        assert_eq!(code(&out), 0);
        let out = run(&xdg, &["config", "get", "render.mode"]);
        assert_eq!(text(&out.stdout), "adaptive\n");
    }

    #[test]
    fn broken_config_exits_9_and_is_not_overwritten() {
        let xdg = TempDir::new().unwrap();
        let file = xdg.path().join("bte/config.toml");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "render = [").unwrap();

        for args in [
            &["config", "show"][..],
            &["config", "set", "render.mode", "edge"],
        ] {
            let out = run(&xdg, args);
            assert_eq!(code(&out), 9, "{args:?}");
            assert!(text(&out.stderr).contains("config.toml"));
        }
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "render = [");

        let (_d, input) = temp_file("clip.mp4");
        let out = run(&xdg, &["play", input.to_str().unwrap()]);
        assert_eq!(code(&out), 9, "play must surface a broken config");
    }
}
