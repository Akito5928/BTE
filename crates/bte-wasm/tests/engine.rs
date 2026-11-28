use std::io::Cursor;

use bte::render::color::{ColorDepth, Rgb};
use bte::render::{render_dots, render_still};
use bte_wasm::engine::{Engine, MAX_PIXELS, Settings, pack_cells, parse_depth};
use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Frame, ImageFormat, Rgba, RgbaImage};

fn gradient(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([
            (x * 255 / w.max(1)) as u8,
            (y * 255 / h.max(1)) as u8,
            ((x ^ y) * 4 % 256) as u8,
            255,
        ])
    })
}

fn png(img: &RgbaImage) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png).unwrap();
    buf.into_inner()
}

fn small(cols: u32, rows: u32) -> Settings {
    Settings {
        cols,
        rows,
        ..Settings::default()
    }
}

fn engine_with(img: &RgbaImage, s: Settings) -> Engine {
    let mut e = Engine::new();
    e.set_settings(s).unwrap();
    e.load(&png(img)).unwrap();
    e
}

#[test]
fn default_settings_match_the_command_line_defaults() {
    let s = Settings::default();
    let o = s.to_options().unwrap();
    let cfg = bte::config::Config::default();
    assert_eq!(o.mode, cfg.render.mode);
    assert_eq!(o.dither, cfg.render.dither);
    assert_eq!(o.fit, cfg.render.fit);
    assert_eq!(o.scale_filter, cfg.render.scale_filter);
    assert_eq!(o.threshold, cfg.render.threshold);
    assert_eq!(o.cell_aspect, cfg.render.cell_aspect_ratio);
    assert_eq!((o.contrast, o.brightness), (1.0, 0.0));
    assert_eq!(o.background, Rgb::BLACK);
}

#[test]
fn settings_json_uses_camel_case_and_fills_missing_fields() {
    let mut e = Engine::new();
    e.set_settings_json(
        r##"{"mode":"edge","scaleFilter":"nearest","cellAspect":0.45,"background":"#102030"}"##,
    )
    .unwrap();
    let s = e.settings();
    assert_eq!(
        (s.mode.as_str(), s.scale_filter.as_str(), s.cell_aspect),
        ("edge", "nearest", 0.45)
    );
    assert_eq!(s.cols, 120, "missing fields keep their defaults");
}

#[test]
fn invalid_settings_are_rejected_with_a_reason_and_change_nothing() {
    let mut e = Engine::new();
    let before = e.settings().clone();
    for (json, needle) in [
        (r#"{"mode":"nope"}"#, "render.mode"),
        (r#"{"dither":"x"}"#, "render.dither"),
        (r#"{"fit":"x"}"#, "render.fit"),
        (r#"{"scaleFilter":"x"}"#, "scale_filter"),
        (r#"{"threshold":1.5}"#, "render.threshold"),
        (r#"{"threshold":-0.1}"#, "render.threshold"),
        (r#"{"cellAspect":0}"#, "cell_aspect_ratio"),
        (r#"{"cols":0}"#, "columns"),
        (r#"{"cols":1001}"#, "columns"),
        (r#"{"rows":0}"#, "rows"),
        (r#"{"rows":501}"#, "rows"),
        (r#"{"contrast":4.5}"#, "contrast"),
        (r#"{"brightness":-1.5}"#, "brightness"),
        (r#"{"background":"red"}"#, "colour"),
        (r#"{"mode":5}"#, "invalid settings"),
        ("not json", "invalid settings"),
    ] {
        let err = e.set_settings_json(json).unwrap_err();
        assert!(err.contains(needle), "{json}: {err}");
        assert_eq!(e.settings(), &before, "{json} must not change the settings");
    }
}

#[test]
fn rendering_matches_the_cli_pipeline_exactly() {
    let img = gradient(97, 61);
    for (cols, rows) in [(20, 8), (40, 12), (80, 30)] {
        let s = small(cols, rows);
        let options = s.to_options().unwrap();
        let mut e = engine_with(&img, s);
        let expected = render_still(&img, &options);
        assert_eq!(e.render_frame(0).unwrap(), &expected, "{cols}x{rows}");
    }
}

#[test]
fn every_mode_dither_and_fit_matches_the_core() {
    let img = gradient(64, 48);
    for mode in ["adaptive", "luminance", "edge", "solid"] {
        for dither in ["none", "ordered", "floyd-steinberg"] {
            for fit in ["contain", "cover", "fill"] {
                let s = Settings {
                    mode: mode.into(),
                    dither: dither.into(),
                    fit: fit.into(),
                    contrast: 1.3,
                    brightness: 0.1,
                    threshold: 0.4,
                    ..small(24, 10)
                };
                let options = s.to_options().unwrap();
                let mut e = engine_with(&img, s);
                assert_eq!(
                    e.render_frame(0).unwrap(),
                    &render_still(&img, &options),
                    "{mode}/{dither}/{fit}"
                );
            }
        }
    }
}

#[test]
fn changing_settings_after_a_render_gives_fresh_correct_output() {
    let img = gradient(80, 40);
    let mut e = engine_with(&img, small(30, 10));
    let first = e.render_frame(0).unwrap().clone();
    // Threshold only: the resize cache is reused but the picture must change.
    e.set_settings(Settings {
        threshold: 0.9,
        ..small(30, 10)
    })
    .unwrap();
    let dimmer = e.render_frame(0).unwrap().clone();
    assert_ne!(first, dimmer);
    assert_eq!(
        dimmer,
        render_still(
            &img,
            &Settings {
                threshold: 0.9,
                ..small(30, 10)
            }
            .to_options()
            .unwrap()
        )
    );
    // Size change: the cache must be invalidated.
    e.set_settings(small(50, 20)).unwrap();
    let bigger = e.render_frame(0).unwrap().clone();
    assert!(bigger.cols() > first.cols());
    assert_eq!(
        bigger,
        render_still(&img, &small(50, 20).to_options().unwrap())
    );
    // Back again.
    e.set_settings(small(30, 10)).unwrap();
    assert_eq!(e.render_frame(0).unwrap(), &first);
}

#[test]
fn transparent_pixels_are_composited_over_the_background() {
    let mut img = RgbaImage::from_pixel(16, 16, Rgba([255, 255, 255, 0]));
    img.put_pixel(0, 0, Rgba([255, 255, 255, 255]));
    let on_black = engine_with(&img, small(8, 4))
        .render_frame(0)
        .unwrap()
        .clone();
    let on_white = engine_with(
        &img,
        Settings {
            background: "#ffffff".into(),
            ..small(8, 4)
        },
    )
    .render_frame(0)
    .unwrap()
    .clone();
    let lit = |f: &bte::render::frame::CellFrame| {
        (0..f.rows())
            .flat_map(|r| (0..f.cols()).map(move |c| (c, r)))
            .filter(|&(c, r)| f.get(c, r).unwrap().braille != ' ')
            .count()
    };
    assert!(
        lit(&on_white) > lit(&on_black) + 10,
        "a white background lights the transparent area"
    );
}

#[test]
fn pre_scaled_video_frames_render_like_the_core() {
    let s = small(30, 10);
    let mut e = Engine::new();
    e.set_settings(s.clone()).unwrap();
    let plan = e.plan(1920, 1080);
    assert_eq!(
        plan,
        bte_wasm::engine::PlanInfo {
            dots_w: 60,
            dots_h: 34,
            crop: None
        }
        .clone()
    );
    let dots = gradient(plan.dots_w, plan.dots_h);
    let frame = e
        .render_rgba(dots.as_raw(), plan.dots_w, plan.dots_h)
        .unwrap()
        .clone();
    let flat = bte::media::image::flatten_alpha(&dots, Rgb::BLACK);
    assert_eq!(frame, render_dots(&flat, &s.to_options().unwrap()));
}

#[test]
fn plan_reports_the_cover_crop() {
    let mut e = Engine::new();
    e.set_settings(Settings {
        fit: "cover".into(),
        ..small(48, 24)
    })
    .unwrap();
    let plan = e.plan(1600, 900);
    assert_eq!((plan.dots_w, plan.dots_h), (96, 96));
    assert_eq!(plan.crop, Some([350, 0, 900, 900]));
    e.set_settings(Settings {
        fit: "fill".into(),
        ..small(48, 24)
    })
    .unwrap();
    assert_eq!(e.plan(1600, 900).crop, None);
}

#[test]
fn render_rgba_validates_its_input() {
    let mut e = Engine::new();
    for (len, w, h) in [(10usize, 2u32, 2u32), (16, 0, 2), (16, 2, 0), (15, 2, 2)] {
        let err = e.render_rgba(&vec![0; len], w, h).unwrap_err();
        assert!(err.contains("RGBA"), "{err}");
    }
    assert!(e.render_rgba(&[0; 16], 2, 2).is_ok());
}

fn gif_bytes(frames: &[(u8, u32)], repeat: Option<Repeat>) -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut enc = GifEncoder::new(&mut buf);
        if let Some(r) = repeat {
            enc.set_repeat(r).unwrap();
        }
        for &(shade, delay_ms) in frames {
            let img = RgbaImage::from_pixel(16, 16, Rgba([shade, shade, shade, 255]));
            enc.encode_frame(Frame::from_parts(
                img,
                0,
                0,
                Delay::from_numer_denom_ms(delay_ms, 1),
            ))
            .unwrap();
        }
    }
    buf
}

#[test]
fn gifs_report_frame_timing_and_render_each_frame() {
    let data = gif_bytes(&[(0, 100), (255, 200), (128, 50)], Some(Repeat::Infinite));
    let mut e = Engine::new();
    e.set_settings(small(8, 4)).unwrap();
    let info = e.load(&data).unwrap();
    assert_eq!((info.kind, info.frames, info.animated), ("gif", 3, true));
    assert_eq!((info.width, info.height), (16, 16));
    assert_eq!(info.loop_count, Some(0));
    assert_eq!(info.durations.len(), 3);
    assert!((info.durations[1] - 0.2).abs() < 1e-9);
    assert!((info.total - 0.35).abs() < 1e-9);

    let blank = e.render_frame(0).unwrap().clone();
    let full = e.render_frame(1).unwrap().clone();
    assert_ne!(blank, full, "different frames render differently");
    assert_eq!(e.frame_count(), 3);
    // Out-of-range indexes clamp to the last frame instead of failing.
    let last = e.render_frame(2).unwrap().clone();
    assert_eq!(e.render_frame(999).unwrap(), &last);
}

#[test]
fn a_single_frame_gif_is_a_still() {
    let mut e = Engine::new();
    let info = e.load(&gif_bytes(&[(200, 100)], None)).unwrap();
    assert!(!info.animated);
    assert_eq!(info.loop_count, None);
}

#[test]
fn unsupported_and_broken_input_is_rejected_cleanly() {
    let mut e = Engine::new();
    let video = e.load(b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom").unwrap_err();
    assert!(
        video.contains("videos are played by the browser"),
        "{video}"
    );
    assert!(e.load(b"hello world").is_err());
    assert!(e.load(b"").is_err());
    let good = png(&gradient(32, 32));
    assert!(e.load(&good[..good.len() / 2]).is_err(), "truncated PNG");
    assert!(
        e.render_frame(0).unwrap_err().contains("no image"),
        "a failed load leaves nothing behind"
    );
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn png_header_only(w: u32, h: u32) -> Vec<u8> {
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend_from_slice(&13u32.to_be_bytes());
    let mut chunk = b"IHDR".to_vec();
    chunk.extend_from_slice(&ihdr);
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&crc32(&chunk).to_be_bytes());
    // The decoder only reports the size once it has seen the start of the image data.
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(b"IDAT");
    out.extend_from_slice(&crc32(b"IDAT").to_be_bytes());
    out
}

#[test]
fn oversized_images_are_refused_before_decoding() {
    let mut e = Engine::new();
    let side = (MAX_PIXELS as f64).sqrt() as u32 + 100;
    let err = e.load(&png_header_only(side, side)).unwrap_err();
    assert!(err.contains("too large"), "{err}");
}

#[test]
fn exports_need_a_rendered_frame_and_match_the_core() {
    let img = gradient(64, 32);
    let mut e = Engine::new();
    e.set_settings(small(20, 6)).unwrap();
    assert!(
        e.export_text(false)
            .unwrap_err()
            .contains("nothing has been rendered")
    );
    assert!(e.export_ansi("truecolor").is_err());
    assert!(e.export_html("t", false).is_err());

    e.load(&png(&img)).unwrap();
    let frame = e.render_frame(0).unwrap().clone();
    assert_eq!(
        e.export_ansi("truecolor").unwrap(),
        frame.to_ansi_with_depth(0, ColorDepth::TrueColor)
    );
    assert_eq!(
        e.export_ansi("256").unwrap(),
        frame.to_ansi_with_depth(0, ColorDepth::Ansi256)
    );
    assert_eq!(
        e.export_ansi("16").unwrap(),
        frame.to_ansi_with_depth(0, ColorDepth::Ansi16)
    );
    assert_eq!(
        e.export_ansi("mono").unwrap(),
        frame.to_ansi_with_depth(0, ColorDepth::Mono)
    );
    assert!(!e.export_ansi("mono").unwrap().contains('\x1b'));
    assert!(
        e.export_ansi("rgb")
            .unwrap_err()
            .contains("unknown colour depth")
    );

    let text = e.export_text(false).unwrap();
    assert_eq!(text.lines().count(), frame.rows());
    assert!(text.chars().any(|c| ('\u{2801}'..='\u{28FF}').contains(&c)));
    let padded = e.export_text(true).unwrap();
    assert!(padded.lines().all(|l| l.chars().count() == frame.cols()));

    let html = e.export_html("my <pic>", false).unwrap();
    assert!(html.contains("<title>my &lt;pic&gt;</title>") && html.contains("color:#"));
    let mono = e.export_html("m", true).unwrap();
    assert!(
        !mono.contains("color:#")
            || mono.matches("color:#ffffff").count() == mono.matches("color:#").count()
    );
}

#[test]
fn clearing_releases_the_media() {
    let mut e = engine_with(&gradient(32, 32), small(10, 5));
    e.render_frame(0).unwrap();
    e.clear();
    assert_eq!(e.frame_count(), 0);
    assert!(e.last_frame().is_none());
    assert!(e.render_frame(0).is_err());
}

#[test]
fn packed_cells_use_four_bytes_per_cell() {
    let mut e = engine_with(&gradient(32, 32), small(10, 5));
    let frame = e.render_frame(0).unwrap().clone();
    let packed = pack_cells(&frame);
    assert_eq!(packed.len(), frame.cols() * frame.rows() * 4);
    for row in 0..frame.rows() {
        for col in 0..frame.cols() {
            let i = (row * frame.cols() + col) * 4;
            let cell = frame.get(col, row).unwrap();
            if cell.braille == ' ' {
                assert_eq!(&packed[i..i + 4], &[0, 0, 0, 0]);
            } else {
                assert_eq!(u32::from(packed[i]), cell.braille as u32 - 0x2800);
                assert_eq!(
                    &packed[i + 1..i + 4],
                    &[cell.foreground.r, cell.foreground.g, cell.foreground.b]
                );
            }
        }
    }
}

#[test]
fn depth_names() {
    assert_eq!(parse_depth("truecolor"), Ok(ColorDepth::TrueColor));
    assert_eq!(parse_depth("256"), Ok(ColorDepth::Ansi256));
    assert_eq!(parse_depth("16"), Ok(ColorDepth::Ansi16));
    assert_eq!(parse_depth("mono"), Ok(ColorDepth::Mono));
    assert!(parse_depth("").is_err());
}

#[test]
fn browser_decoded_pixels_render_like_a_file() {
    let img = gradient(48, 36);
    let mut from_file = engine_with(&img, small(24, 8));
    let mut from_pixels = Engine::new();
    from_pixels.set_settings(small(24, 8)).unwrap();
    let info = from_pixels.load_rgba(img.as_raw(), 48, 36).unwrap();
    assert_eq!(
        (info.kind, info.width, info.height, info.animated),
        ("image", 48, 36, false)
    );
    assert_eq!(
        from_pixels.render_frame(0).unwrap(),
        from_file.render_frame(0).unwrap()
    );
}

#[test]
fn browser_decoded_pixels_are_validated() {
    let mut e = Engine::new();
    assert!(e.load_rgba(&[0; 15], 2, 2).unwrap_err().contains("RGBA"));
    assert!(e.load_rgba(&[], 0, 0).is_err());
    let huge = e.load_rgba(&[0; 4], 100_000, 100_000).unwrap_err();
    assert!(huge.contains("RGBA") || huge.contains("too large"));
}
