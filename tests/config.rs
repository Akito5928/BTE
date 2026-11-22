use std::fs;

use bte::app::dispatch;
use bte::cli::{Command, ConfigCommand};
use bte::config::store::ConfigStore;
use bte::config::{
    ColorMode, Config, DitherMode, FitMode, Override, RenderMode, ScaleFilter, resolve,
};
use bte::error::{AppExitCode, BteError, ConfigError};
use tempfile::TempDir;

const SPEC_DEFAULTS: &str = r#"
[render]
mode = "adaptive"
color = "auto"
fit = "contain"
dither = "none"
threshold = 0.50
cell_aspect_ratio = 0.50
scale_filter = "lanczos3"

[player]
audio = true
volume = 0.80
speed = 1.00
loop_playback = false
frame_skip = true
status_bar = true

[terminal]
alternate_screen = true
hide_cursor = true
resize_debounce_ms = 150

[ffmpeg]
path = ""
ffprobe_path = ""
"#;

fn store_in(dir: &TempDir) -> ConfigStore {
    ConfigStore::new(dir.path().join("bte").join("config.toml"))
}

#[test]
fn default_values_match_specification() {
    let config = Config::default();
    assert_eq!(config.render.mode, RenderMode::Adaptive);
    assert_eq!(config.render.color, ColorMode::Auto);
    assert_eq!(config.render.fit, FitMode::Contain);
    assert_eq!(config.render.dither, DitherMode::None);
    assert_eq!(config.render.threshold, 0.5);
    assert_eq!(config.render.cell_aspect_ratio, 0.5);
    assert_eq!(config.render.scale_filter, ScaleFilter::Lanczos3);
    assert!(config.player.audio);
    assert_eq!(config.player.volume, 0.8);
    assert_eq!(config.player.speed, 1.0);
    assert!(!config.player.loop_playback);
    assert!(config.player.frame_skip);
    assert!(config.player.status_bar);
    assert!(config.terminal.alternate_screen);
    assert!(config.terminal.hide_cursor);
    assert_eq!(config.terminal.resize_debounce_ms, 150);
    assert_eq!(config.ffmpeg.path, "");
    assert_eq!(config.ffmpeg.ffprobe_path, "");
    config.validate().expect("defaults are valid");
}

#[test]
fn specification_toml_parses_to_defaults() {
    assert_eq!(
        Config::from_toml_str(SPEC_DEFAULTS).unwrap(),
        Config::default()
    );
}

#[test]
fn toml_round_trip() {
    let mut config = Config::default();
    config.set("render.mode", "edge").unwrap();
    config.set("player.volume", "0.25").unwrap();
    config.set("ffmpeg.path", "C:\\Tools\\ffmpeg.exe").unwrap();
    let text = config.to_toml_string().unwrap();
    assert!(text.contains("[render]") && text.contains("[ffmpeg]"));
    assert_eq!(Config::from_toml_str(&text).unwrap(), config);
}

#[test]
fn empty_and_partial_files_merge_with_defaults() {
    assert_eq!(Config::from_toml_str("").unwrap(), Config::default());
    let partial = Config::from_toml_str("[render]\nmode = \"solid\"\n").unwrap();
    assert_eq!(partial.render.mode, RenderMode::Solid);
    assert_eq!(partial.render.threshold, 0.5);
    assert_eq!(partial.player, Config::default().player);
}

#[test]
fn get_returns_plain_values() {
    let config = Config::default();
    assert_eq!(config.get("render.mode").unwrap(), "adaptive");
    assert_eq!(config.get("render.color").unwrap(), "auto");
    assert_eq!(config.get("render.threshold").unwrap(), "0.5");
    assert_eq!(config.get("player.audio").unwrap(), "true");
    assert_eq!(config.get("terminal.resize_debounce_ms").unwrap(), "150");
    assert_eq!(config.get("ffmpeg.path").unwrap(), "");
}

#[test]
fn set_changes_values_with_type_checking() {
    let mut config = Config::default();
    config.set("render.mode", "luminance").unwrap();
    config.set("render.color", "256").unwrap();
    config.set("render.dither", "floyd-steinberg").unwrap();
    config.set("render.threshold", "0.3").unwrap();
    config.set("player.loop_playback", "true").unwrap();
    config.set("terminal.resize_debounce_ms", "200").unwrap();
    assert_eq!(config.render.mode, RenderMode::Luminance);
    assert_eq!(config.render.color, ColorMode::Ansi256);
    assert_eq!(config.render.dither, DitherMode::FloydSteinberg);
    assert_eq!(config.render.threshold, 0.3);
    assert!(config.player.loop_playback);
    assert_eq!(config.terminal.resize_debounce_ms, 200);
}

#[test]
fn invalid_set_is_rejected_and_leaves_config_unchanged() {
    let cases: [(&str, &str); 9] = [
        ("render.threshold", "1.5"),
        ("render.threshold", "-0.1"),
        ("render.threshold", "abc"),
        ("render.mode", "nope"),
        ("player.volume", "2"),
        ("player.speed", "0"),
        ("player.audio", "maybe"),
        ("terminal.resize_debounce_ms", "-5"),
        ("render.cell_aspect_ratio", "0"),
    ];
    for (key, value) in cases {
        let mut config = Config::default();
        let err = config.set(key, value).expect_err(key);
        assert!(
            matches!(err, ConfigError::InvalidValue { .. }),
            "{key}={value}: {err}"
        );
        assert_eq!(config, Config::default(), "{key}={value} changed config");
    }
}

#[test]
fn unknown_keys_and_sections_are_rejected() {
    let mut config = Config::default();
    assert!(matches!(
        config.get("render.nope"),
        Err(ConfigError::UnknownKey(_))
    ));
    assert!(matches!(config.get(""), Err(ConfigError::UnknownKey(_))));
    assert!(matches!(
        config.get("render"),
        Err(ConfigError::KeyIsSection(_))
    ));
    assert!(matches!(
        config.set("nope", "1"),
        Err(ConfigError::UnknownKey(_))
    ));
    assert!(matches!(
        config.set("player", "1"),
        Err(ConfigError::KeyIsSection(_))
    ));
}

#[test]
fn invalid_toml_is_rejected() {
    assert!(matches!(
        Config::from_toml_str("render = ["),
        Err(ConfigError::Parse(_))
    ));
    assert!(matches!(
        Config::from_toml_str("[render]\nmode = \"bogus\"\n"),
        Err(ConfigError::Parse(_))
    ));
    assert!(matches!(
        Config::from_toml_str("[render]\nthreshold = \"high\"\n"),
        Err(ConfigError::Parse(_))
    ));
    assert!(matches!(
        Config::from_toml_str("[render]\nunknown_key = 1\n"),
        Err(ConfigError::Parse(_))
    ));
    assert!(matches!(
        Config::from_toml_str("[render]\nthreshold = 2.0\n"),
        Err(ConfigError::InvalidValue { .. })
    ));
}

#[test]
fn missing_file_yields_defaults_without_creating_anything() {
    let dir = TempDir::new().unwrap();
    let store = store_in(&dir);
    assert_eq!(store.load_or_default().unwrap(), Config::default());
    assert!(!store.path().exists());
    assert!(!dir.path().join("bte").exists());
}

#[test]
fn save_then_load_round_trips_and_creates_directories() {
    let dir = TempDir::new().unwrap();
    let store = store_in(&dir);
    let mut config = Config::default();
    config.set("render.fit", "cover").unwrap();
    store.save(&config).unwrap();
    assert!(store.path().is_file());
    assert_eq!(store.load_or_default().unwrap(), config);
    // No temporary files are left behind.
    let leftovers: Vec<_> = fs::read_dir(store.path().parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(leftovers.len(), 1, "{leftovers:?}");
}

#[test]
fn broken_file_is_reported_and_never_overwritten() {
    let dir = TempDir::new().unwrap();
    let store = store_in(&dir);
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    let broken = "render = [\n";
    fs::write(store.path(), broken).unwrap();

    let err = store.load_or_default().unwrap_err();
    assert!(matches!(err, ConfigError::File { .. }));
    assert!(err.to_string().contains("config.toml"));
    assert_eq!(BteError::from(err).exit_code(), AppExitCode::Config);
    assert_eq!(fs::read_to_string(store.path()).unwrap(), broken);

    // `config set` must also refuse and leave the file untouched.
    let mut out = Vec::new();
    let result = dispatch(
        Command::Config {
            action: ConfigCommand::Set {
                key: "render.mode".into(),
                value: "edge".into(),
            },
        },
        Some(&store),
        &mut out,
    );
    assert!(matches!(result, Err(BteError::Config(_))));
    assert_eq!(fs::read_to_string(store.path()).unwrap(), broken);
}

#[test]
fn out_of_range_value_in_file_is_reported_with_path() {
    let dir = TempDir::new().unwrap();
    let store = store_in(&dir);
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(store.path(), "[player]\nvolume = 9.0\n").unwrap();
    let err = store.load_or_default().unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("player.volume"), "{msg}");
    assert!(msg.contains("config.toml"), "{msg}");
}

#[test]
fn reset_restores_defaults_and_writes_the_file() {
    let dir = TempDir::new().unwrap();
    let store = store_in(&dir);
    let mut config = Config::default();
    config.set("render.mode", "edge").unwrap();
    store.save(&config).unwrap();

    let reset = store.reset().unwrap();
    assert_eq!(reset, Config::default());
    assert_eq!(store.load_or_default().unwrap(), Config::default());
    let text = fs::read_to_string(store.path()).unwrap();
    assert!(text.contains("mode = \"adaptive\""));
}

#[test]
fn reset_replaces_a_broken_file_on_explicit_request() {
    let dir = TempDir::new().unwrap();
    let store = store_in(&dir);
    fs::create_dir_all(store.path().parent().unwrap()).unwrap();
    fs::write(store.path(), "not toml [[[").unwrap();
    store.reset().unwrap();
    assert_eq!(store.load_or_default().unwrap(), Config::default());
}

#[test]
fn layers_resolve_cli_over_env_over_file_over_default() {
    let mut file = Config::default();
    file.set("render.mode", "edge").unwrap();
    file.set("render.threshold", "0.2").unwrap();
    file.set("player.volume", "0.1").unwrap();

    let env = [
        Override::new("render.mode", "solid"),
        Override::new("render.threshold", "0.4"),
    ];
    let cli = [Override::new("render.threshold", "0.9")];

    let resolved = resolve(file, &env, &cli).unwrap();
    assert_eq!(resolved.render.mode, RenderMode::Solid); // env beats file
    assert_eq!(resolved.render.threshold, 0.9); // cli beats env and file
    assert_eq!(resolved.player.volume, 0.1); // file beats default
    assert_eq!(resolved.render.fit, FitMode::Contain); // default
}

#[test]
fn invalid_override_is_an_error() {
    let err = resolve(
        Config::default(),
        &[Override::new("render.threshold", "7")],
        &[],
    )
    .unwrap_err();
    assert!(matches!(err, ConfigError::InvalidValue { .. }));
}

#[test]
fn config_commands_dispatch_end_to_end() {
    let dir = TempDir::new().unwrap();
    let store = store_in(&dir);
    let run = |action: ConfigCommand| {
        let mut out = Vec::new();
        dispatch(Command::Config { action }, Some(&store), &mut out)
            .map(|()| String::from_utf8(out).unwrap())
    };

    let shown = run(ConfigCommand::Show).unwrap();
    assert_eq!(Config::from_toml_str(&shown).unwrap(), Config::default());

    run(ConfigCommand::Set {
        key: "render.mode".into(),
        value: "edge".into(),
    })
    .unwrap();
    assert_eq!(
        run(ConfigCommand::Get {
            key: "render.mode".into()
        })
        .unwrap(),
        "edge\n"
    );

    run(ConfigCommand::Reset).unwrap();
    assert_eq!(
        run(ConfigCommand::Get {
            key: "render.mode".into()
        })
        .unwrap(),
        "adaptive\n"
    );

    let err = run(ConfigCommand::Get {
        key: "no.such".into(),
    })
    .unwrap_err();
    assert_eq!(err.exit_code(), AppExitCode::Config);
}
