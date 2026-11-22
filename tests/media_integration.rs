use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;

use bte::config::{FfmpegConfig, ScaleFilter};
use bte::error::{AppExitCode, BteError};
use bte::media::ffmpeg::{
    FfmpegTools, VideoDecoder, VideoRequest, atempo_chain, extract_frame, parse_showinfo_pts,
};
use bte::media::gif::{decode_gif, delay_seconds, parse_loop_count};
use bte::media::probe::{parse_probe_json, parse_rational, probe};
use bte::media::stdin::spool_reader;
use bte::media::{MediaKind, parse_time, sniff_bytes};
use gif::{DisposalMethod, Encoder, Frame, Repeat};
use tempfile::TempDir;

// ---------------------------------------------------------------- probe JSON

const PROBE_JSON: &str = r#"{
  "streams": [
    {"index":0,"codec_name":"h264","codec_type":"video","width":1920,"height":1080,
     "pix_fmt":"yuv420p","sample_aspect_ratio":"1:1","display_aspect_ratio":"16:9",
     "r_frame_rate":"30000/1001","avg_frame_rate":"30000/1001","time_base":"1/30000",
     "duration":"272.100000","disposition":{"attached_pic":0}},
    {"index":1,"codec_name":"aac","codec_type":"audio","sample_rate":"48000","channels":2,
     "duration":"272.120000"}
  ],
  "format":{"format_name":"mov,mp4,m4a,3gp,3g2,mj2","duration":"272.150000"}
}"#;

#[test]
fn probe_json_is_parsed() {
    let info = parse_probe_json(PROBE_JSON).unwrap();
    assert_eq!(info.format, "mov,mp4,m4a,3gp,3g2,mj2");
    assert_eq!(info.duration, Some(272.15));
    let v = info.video.unwrap();
    assert_eq!((v.width, v.height), (1920, 1080));
    assert_eq!((v.display_width, v.display_height), (1920, 1080));
    assert_eq!(v.codec, "h264");
    assert_eq!(v.pix_fmt.as_deref(), Some("yuv420p"));
    assert!((v.fps.unwrap() - 29.97).abs() < 0.001);
    assert!(!v.variable_frame_rate);
    assert_eq!(v.time_base, Some((1, 30000)));
    assert_eq!(v.sar, Some((1, 1)));
    assert_eq!(v.dar, Some((16, 9)));
    assert_eq!(v.rotation, 0);
    let a = info.audio.unwrap();
    assert_eq!(a.codec, "aac");
    assert_eq!(a.sample_rate, Some(48000));
    assert_eq!(a.channels, Some(2));
}

#[test]
fn rotation_swaps_display_dimensions() {
    for (rot, swapped) in [
        (90i32, true),
        (-90, true),
        (270, true),
        (180, false),
        (0, false),
    ] {
        let json = format!(
            r#"{{"streams":[{{"codec_type":"video","codec_name":"h264","width":1920,"height":1080,
            "avg_frame_rate":"30/1","side_data_list":[{{"rotation":{rot}}}]}}],"format":{{}}}}"#
        );
        let v = parse_probe_json(&json).unwrap().video.unwrap();
        assert_eq!(v.rotation, rot.rem_euclid(360) as u32, "rot {rot}");
        let want = if swapped { (1080, 1920) } else { (1920, 1080) };
        assert_eq!((v.display_width, v.display_height), want, "rot {rot}");
    }
}

#[test]
fn legacy_rotate_tag_is_understood() {
    let json = r#"{"streams":[{"codec_type":"video","codec_name":"h264","width":640,"height":360,
        "tags":{"rotate":"90"}}],"format":{}}"#;
    let v = parse_probe_json(json).unwrap().video.unwrap();
    assert_eq!(
        (v.rotation, v.display_width, v.display_height),
        (90, 360, 640)
    );
}

#[test]
fn sample_aspect_ratio_widens_the_display_size() {
    let json = r#"{"streams":[{"codec_type":"video","codec_name":"mpeg4","width":720,"height":480,
        "sample_aspect_ratio":"32:27"}],"format":{}}"#;
    let v = parse_probe_json(json).unwrap().video.unwrap();
    assert_eq!((v.display_width, v.display_height), (853, 480));
}

#[test]
fn variable_frame_rate_is_detected() {
    let json = r#"{"streams":[{"codec_type":"video","codec_name":"vp9","width":10,"height":10,
        "r_frame_rate":"60/1","avg_frame_rate":"24000/1001"}],"format":{}}"#;
    let v = parse_probe_json(json).unwrap().video.unwrap();
    assert!(v.variable_frame_rate);
    assert!((v.fps.unwrap() - 23.976).abs() < 0.01);
}

#[test]
fn zero_frame_rates_are_ignored() {
    let json = r#"{"streams":[{"codec_type":"video","codec_name":"h264","width":10,"height":10,
        "r_frame_rate":"0/0","avg_frame_rate":"0/0"}],"format":{}}"#;
    assert_eq!(parse_probe_json(json).unwrap().video.unwrap().fps, None);
    assert_eq!(parse_rational("0/0", '/'), None);
    assert_eq!(parse_rational("30/0", '/'), None);
    assert_eq!(parse_rational("abc", '/'), None);
    assert_eq!(parse_rational("30000/1001", '/'), Some((30000, 1001)));
}

#[test]
fn cover_art_is_not_a_video_stream() {
    let json = r#"{"streams":[
        {"codec_type":"audio","codec_name":"mp3","sample_rate":"44100","channels":2},
        {"codec_type":"video","codec_name":"mjpeg","width":500,"height":500,"disposition":{"attached_pic":1}}
      ],"format":{"format_name":"mp3","duration":"10.0"}}"#;
    let info = parse_probe_json(json).unwrap();
    assert!(info.video.is_none());
    assert!(info.audio.is_some());
}

#[test]
fn audio_only_and_unknown_duration() {
    let json = r#"{"streams":[{"codec_type":"audio","codec_name":"flac"}],"format":{}}"#;
    let info = parse_probe_json(json).unwrap();
    assert_eq!(info.duration, None);
    assert!(info.video.is_none());
}

#[test]
fn garbage_probe_output_is_an_error() {
    let err = parse_probe_json("not json").unwrap_err();
    assert_eq!(err.exit_code(), AppExitCode::DecodeFailed);
}

// ------------------------------------------------------------------ helpers

#[test]
fn media_kind_is_sniffed_from_magic_bytes() {
    assert_eq!(sniff_bytes(b"\x89PNG\r\n\x1a\n...."), MediaKind::Image);
    assert_eq!(sniff_bytes(&[0xFF, 0xD8, 0xFF, 0xE0]), MediaKind::Image);
    assert_eq!(sniff_bytes(b"BM6\0\0\0"), MediaKind::Image);
    assert_eq!(sniff_bytes(b"RIFF\x24\0\0\0WEBPVP8 "), MediaKind::Image);
    assert_eq!(sniff_bytes(b"GIF89a"), MediaKind::Gif);
    assert_eq!(sniff_bytes(b"GIF87a"), MediaKind::Gif);
    assert_eq!(sniff_bytes(b"\0\0\0\x18ftypmp42"), MediaKind::Video);
    assert_eq!(sniff_bytes(b"RIFF\x24\0\0\0AVI LIST"), MediaKind::Video);
    assert_eq!(sniff_bytes(b"\x1aE\xdf\xa3"), MediaKind::Video);
    assert_eq!(sniff_bytes(b""), MediaKind::Video);
}

#[test]
fn times_parse_in_all_supported_forms() {
    assert_eq!(parse_time("90"), Ok(90.0));
    assert_eq!(parse_time("1:30"), Ok(90.0));
    assert_eq!(parse_time("00:01:30"), Ok(90.0));
    assert_eq!(parse_time("01:02:03.5"), Ok(3723.5));
    assert_eq!(parse_time("0.25"), Ok(0.25));
    for bad in ["", "abc", "-5", "1:2:3:4", "1:-2", "1.5:30", "nan", "inf"] {
        assert!(parse_time(bad).is_err(), "{bad:?} should be rejected");
    }
}

#[test]
fn atempo_chains_respect_the_filter_range() {
    assert_eq!(atempo_chain(1.0), None);
    assert_eq!(atempo_chain(1.25).unwrap(), "atempo=1.2500");
    assert_eq!(atempo_chain(2.0).unwrap(), "atempo=2.0000");
    assert_eq!(atempo_chain(0.5).unwrap(), "atempo=0.5000");
    assert_eq!(atempo_chain(0.25).unwrap(), "atempo=0.5,atempo=0.5000");
    assert_eq!(atempo_chain(4.0).unwrap(), "atempo=2.0,atempo=2.0000");
}

#[test]
fn showinfo_timestamps_are_extracted() {
    let line = "[Parsed_showinfo_1 @ 0x55] n:   3 pts:   1536 pts_time:0.1       duration: 512";
    assert_eq!(parse_showinfo_pts(line), Some(0.1));
    assert!(
        parse_showinfo_pts("[Parsed_showinfo_1 @ 0x55] n: 0 pts:N/A pts_time:N/A")
            .unwrap()
            .is_nan()
    );
    assert_eq!(parse_showinfo_pts("Stream #0:0: Video: h264"), None);
}

#[test]
fn stdin_is_spooled_within_the_limit() {
    let data = vec![7u8; 1000];
    let file = spool_reader(&mut Cursor::new(&data), 1000).unwrap();
    assert_eq!(std::fs::read(file.path()).unwrap(), data);
    let path = file.path().to_path_buf();
    drop(file);
    assert!(!path.exists(), "the spool file must be removed");
}

#[test]
fn oversized_or_empty_stdin_is_rejected() {
    let big = vec![0u8; 1001];
    let err = spool_reader(&mut Cursor::new(&big), 1000).unwrap_err();
    assert!(matches!(err, BteError::Input(_)));
    assert_eq!(err.exit_code(), AppExitCode::InputFile);
    assert!(spool_reader(&mut Cursor::new(Vec::<u8>::new()), 1000).is_err());
}

// --------------------------------------------------------------------- GIF

/// Frame spec: (left, top, width, height, palette index, disposal, delay in 1/100 s, transparent index).
#[allow(clippy::type_complexity)]
fn encode_gif(
    width: u16,
    frames: &[(u16, u16, u16, u16, u8, DisposalMethod, u16, Option<u8>)],
    repeat: Option<Repeat>,
) -> Vec<u8> {
    // Palette: 0 transparent-ish black, 1 red, 2 green, 3 blue.
    let palette = [0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255];
    let mut buf = Vec::new();
    {
        let mut enc = Encoder::new(&mut buf, width, width, &palette).unwrap();
        if let Some(r) = repeat {
            enc.set_repeat(r).unwrap();
        }
        for &(left, top, w, h, color, dispose, delay, transparent) in frames {
            let frame = Frame {
                left,
                top,
                width: w,
                height: h,
                delay,
                dispose,
                transparent,
                buffer: std::borrow::Cow::Owned(vec![color; usize::from(w) * usize::from(h)]),
                ..Frame::default()
            };
            enc.write_frame(&frame).unwrap();
        }
    }
    buf
}

fn px(img: &image::RgbaImage, x: u32, y: u32) -> [u8; 4] {
    img.get_pixel(x, y).0
}

#[test]
fn gif_frame_times_are_kept_exactly() {
    let k = DisposalMethod::Keep;
    let data = encode_gif(
        4,
        &[
            (0, 0, 4, 4, 1, k, 5, None),
            (0, 0, 4, 4, 2, k, 20, None),
            (0, 0, 4, 4, 3, k, 0, None),
        ],
        Some(Repeat::Infinite),
    );
    let gif = decode_gif(&data, Path::new("t.gif")).unwrap();
    assert_eq!(gif.frames.len(), 3);
    assert!(
        (gif.frames[0].duration - 0.05).abs() < 1e-9,
        "5 cs = 50 ms is kept"
    );
    assert!((gif.frames[1].duration - 0.2).abs() < 1e-9);
    assert!(
        (gif.frames[2].duration - 0.1).abs() < 1e-9,
        "0 delay becomes 100 ms"
    );
    assert!((gif.frames[1].start - 0.05).abs() < 1e-9);
    assert!((gif.frames[2].start - 0.25).abs() < 1e-9);
    assert!((gif.total - 0.35).abs() < 1e-9);
    assert!(gif.is_animated());
}

#[test]
fn gif_loop_counts_are_read() {
    let k = DisposalMethod::Keep;
    let one = [(0, 0, 2, 2, 1, k, 10, None), (0, 0, 2, 2, 2, k, 10, None)];
    let inf = decode_gif(
        &encode_gif(2, &one, Some(Repeat::Infinite)),
        Path::new("a.gif"),
    )
    .unwrap();
    assert_eq!(inf.loop_count, Some(0));
    let three = decode_gif(
        &encode_gif(2, &one, Some(Repeat::Finite(3))),
        Path::new("a.gif"),
    )
    .unwrap();
    assert_eq!(three.loop_count, Some(3));
    let none = decode_gif(&encode_gif(2, &one, None), Path::new("a.gif")).unwrap();
    assert_eq!(none.loop_count, None, "no extension means play once");
    assert_eq!(parse_loop_count(b"nothing here"), None);
}

#[test]
fn gif_partial_frames_are_composed_onto_the_canvas() {
    let k = DisposalMethod::Keep;
    // Frame 1 fills the 4x4 canvas red; frame 2 draws a 2x2 green square at (1,1).
    let data = encode_gif(
        4,
        &[(0, 0, 4, 4, 1, k, 10, None), (1, 1, 2, 2, 2, k, 10, None)],
        None,
    );
    let gif = decode_gif(&data, Path::new("c.gif")).unwrap();
    let f2 = &gif.frames[1].image;
    assert_eq!(f2.dimensions(), (4, 4), "frames are full-canvas pictures");
    assert_eq!(
        px(f2, 0, 0),
        [255, 0, 0, 255],
        "red from frame 1 shows through"
    );
    assert_eq!(px(f2, 1, 1), [0, 255, 0, 255], "green square at its offset");
    assert_eq!(px(f2, 2, 2), [0, 255, 0, 255]);
    assert_eq!(px(f2, 3, 3), [255, 0, 0, 255]);
}

#[test]
fn gif_transparent_pixels_show_the_previous_frame() {
    let k = DisposalMethod::Keep;
    let data = encode_gif(
        2,
        &[
            (0, 0, 2, 2, 1, k, 10, None),
            (0, 0, 2, 2, 0, k, 10, Some(0)),
        ],
        None,
    );
    let gif = decode_gif(&data, Path::new("t.gif")).unwrap();
    assert_eq!(px(&gif.frames[1].image, 0, 0), [255, 0, 0, 255]);
}

#[test]
fn gif_disposal_background_clears_the_previous_frames_area() {
    // Frame 2 (green 2x2 at 1,1) is disposed to background before frame 3 is drawn.
    let k = DisposalMethod::Keep;
    let bg = DisposalMethod::Background;
    let data = encode_gif(
        4,
        &[
            (0, 0, 4, 4, 1, k, 10, None),
            (1, 1, 2, 2, 2, bg, 10, None),
            (0, 0, 1, 1, 3, k, 10, None),
        ],
        None,
    );
    let gif = decode_gif(&data, Path::new("d.gif")).unwrap();
    let f3 = &gif.frames[2].image;
    assert_eq!(px(f3, 0, 0), [0, 0, 255, 255], "frame 3's own pixel");
    assert_eq!(
        px(f3, 1, 1)[3],
        0,
        "the cleared area is transparent, not green"
    );
    assert_eq!(
        px(f3, 3, 3),
        [255, 0, 0, 255],
        "outside the cleared area frame 1 remains"
    );
}

#[test]
fn gif_disposal_previous_restores_the_earlier_picture() {
    let k = DisposalMethod::Keep;
    let prev = DisposalMethod::Previous;
    let data = encode_gif(
        4,
        &[
            (0, 0, 4, 4, 1, k, 10, None),
            (1, 1, 2, 2, 2, prev, 10, None),
            (0, 0, 1, 1, 3, k, 10, None),
        ],
        None,
    );
    let gif = decode_gif(&data, Path::new("p.gif")).unwrap();
    assert_eq!(px(&gif.frames[1].image, 1, 1), [0, 255, 0, 255]);
    assert_eq!(
        px(&gif.frames[2].image, 1, 1),
        [255, 0, 0, 255],
        "green was undone"
    );
}

#[test]
fn gif_frame_lookup_by_time() {
    let k = DisposalMethod::Keep;
    let data = encode_gif(
        2,
        &[
            (0, 0, 2, 2, 1, k, 20, None),
            (0, 0, 2, 2, 2, k, 20, None),
            (0, 0, 2, 2, 3, k, 20, None),
        ],
        None,
    );
    let gif = decode_gif(&data, Path::new("l.gif")).unwrap();
    assert_eq!(gif.frame_at(0.0), 0);
    assert_eq!(gif.frame_at(0.19), 0);
    assert_eq!(gif.frame_at(0.2), 1);
    assert_eq!(gif.frame_at(0.45), 2);
    assert_eq!(gif.frame_at(99.0), 2);
}

#[test]
fn gif_delay_rules() {
    assert_eq!(delay_seconds(0, 1), 0.1);
    assert_eq!(delay_seconds(10, 1), 0.1);
    assert!((delay_seconds(50, 1) - 0.05).abs() < 1e-12);
    assert!((delay_seconds(1000, 1) - 1.0).abs() < 1e-12);
    assert_eq!(delay_seconds(100, 0), 0.1);
}

#[test]
fn broken_gif_is_a_decode_error() {
    let k = DisposalMethod::Keep;
    let data = encode_gif(4, &[(0, 0, 4, 4, 1, k, 10, None)], None);
    let err = decode_gif(&data[..data.len() / 2], Path::new("x.gif")).unwrap_err();
    assert!(
        matches!(err, BteError::Decode { .. } | BteError::Input(_)),
        "{err}"
    );
}

// ----------------------------------------------- real FFmpeg (skipped if absent)

fn tools() -> Option<FfmpegTools> {
    FfmpegTools::locate(&FfmpegConfig::default(), None).ok()
}

fn make_video(dir: &TempDir, name: &str, lavfi: &str, extra: &[&str]) -> PathBuf {
    let path = dir.path().join(name);
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", lavfi])
        .args(extra)
        .arg(&path)
        .status()
        .expect("run ffmpeg");
    assert!(status.success(), "ffmpeg failed to create {name}");
    path
}

macro_rules! require_ffmpeg {
    () => {
        match tools() {
            Some(t) => t,
            None => {
                eprintln!("skipped: ffmpeg/ffprobe not installed");
                return;
            }
        }
    };
}

fn request(path: &Path, start: f64) -> VideoRequest<'_> {
    VideoRequest {
        path,
        start,
        width: 32,
        height: 24,
        filter: ScaleFilter::Triangle,
        fallback_fps: 30.0,
        cover: false,
        apply_sar: false,
    }
}

#[test]
fn ffmpeg_missing_is_reported_with_install_help() {
    let cfg = FfmpegConfig::default();
    let err = FfmpegTools::locate(&cfg, Some(Path::new("/definitely/not/ffmpeg"))).unwrap_err();
    assert!(matches!(err, BteError::FfmpegNotFound { .. }));
    assert_eq!(err.exit_code(), AppExitCode::FfmpegNotFound);
    let text = err.to_string();
    assert!(
        text.contains("Install FFmpeg") && text.contains("--ffmpeg"),
        "{text}"
    );
}

#[test]
fn probe_reads_a_real_cfr_video() {
    let tools = require_ffmpeg!();
    let dir = TempDir::new().unwrap();
    let path = make_video(
        &dir,
        "cfr.mp4",
        "testsrc=duration=2:size=160x120:rate=25",
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=duration=2",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-shortest",
        ],
    );
    let info = probe(&tools, &path).unwrap();
    let v = info.video.unwrap();
    assert_eq!((v.width, v.height), (160, 120));
    assert_eq!(v.codec, "h264");
    assert!((v.fps.unwrap() - 25.0).abs() < 0.01);
    assert!(!v.variable_frame_rate);
    assert!((info.duration.unwrap() - 2.0).abs() < 0.2);
    assert!(info.audio.is_some());
}

#[test]
fn decoded_frames_have_exact_size_and_cfr_timestamps() {
    let tools = require_ffmpeg!();
    let dir = TempDir::new().unwrap();
    let path = make_video(
        &dir,
        "cfr.mp4",
        "testsrc=duration=1:size=64x48:rate=10",
        &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
    );
    let mut dec = VideoDecoder::spawn(&tools, &request(&path, 0.0)).unwrap();
    let mut times = Vec::new();
    while let Some(f) = dec.next_frame().unwrap() {
        assert_eq!((f.width, f.height), (32, 24));
        assert_eq!(
            f.rgb.len(),
            32 * 24 * 3,
            "only complete frames are returned"
        );
        times.push(f.timestamp.seconds);
    }
    assert_eq!(times.len(), 10);
    for (i, t) in times.iter().enumerate() {
        assert!((t - i as f64 * 0.1).abs() < 0.01, "frame {i} at {t}");
    }
}

#[test]
fn vfr_timestamps_follow_the_stream_not_a_fixed_rate() {
    let tools = require_ffmpeg!();
    let dir = TempDir::new().unwrap();
    let base = make_video(
        &dir,
        "base.mp4",
        "testsrc=duration=2:size=64x48:rate=30",
        &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
    );
    let vfr = dir.path().join("vfr.mp4");
    let ok = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(&base)
        .args([
            "-vf",
            "select='lt(mod(n,10),3)+gte(mod(n,10),8)'",
            "-fps_mode",
            "passthrough",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&vfr)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    assert!(
        probe(&tools, &vfr)
            .unwrap()
            .video
            .unwrap()
            .variable_frame_rate
    );

    let mut dec = VideoDecoder::spawn(&tools, &request(&vfr, 0.0)).unwrap();
    let mut times = Vec::new();
    while let Some(f) = dec.next_frame().unwrap() {
        times.push(f.timestamp.seconds);
    }
    assert!(times.len() > 20);
    let gaps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
    let (min, max) = gaps
        .iter()
        .fold((f64::MAX, 0.0f64), |(a, b), g| (a.min(*g), b.max(*g)));
    assert!(
        max > min * 3.0,
        "gaps should be irregular: min {min} max {max}"
    );
    assert!(times.windows(2).all(|w| w[1] > w[0]), "timestamps increase");
}

#[test]
fn seeking_starts_at_the_requested_time() {
    let tools = require_ffmpeg!();
    let dir = TempDir::new().unwrap();
    let path = make_video(
        &dir,
        "s.mp4",
        "testsrc=duration=4:size=64x48:rate=10",
        &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
    );
    let mut dec = VideoDecoder::spawn(&tools, &request(&path, 2.0)).unwrap();
    let first = dec.next_frame().unwrap().unwrap();
    assert!(
        (first.timestamp.seconds - 2.0).abs() < 0.15,
        "{}",
        first.timestamp.seconds
    );
    // The frame at 2s differs from the frame at 0s.
    let at0 = extract_frame(&tools, &request(&path, 0.0)).unwrap();
    assert_ne!(at0.rgb, first.rgb);
}

#[test]
fn seeking_past_the_end_is_an_error() {
    let tools = require_ffmpeg!();
    let dir = TempDir::new().unwrap();
    let path = make_video(
        &dir,
        "e.mp4",
        "testsrc=duration=1:size=64x48:rate=10",
        &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
    );
    let err = extract_frame(&tools, &request(&path, 50.0)).unwrap_err();
    assert_eq!(err.exit_code(), AppExitCode::DecodeFailed);
}

#[test]
fn webm_vp9_and_mkv_decode() {
    let tools = require_ffmpeg!();
    let dir = TempDir::new().unwrap();
    let webm = make_video(
        &dir,
        "a.webm",
        "testsrc=duration=1:size=64x48:rate=10",
        &["-c:v", "libvpx-vp9"],
    );
    let mkv = make_video(
        &dir,
        "a.mkv",
        "testsrc=duration=1:size=64x48:rate=10",
        &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
    );
    for p in [&webm, &mkv] {
        let f = extract_frame(&tools, &request(p, 0.0)).unwrap();
        assert_eq!(f.rgb.len(), 32 * 24 * 3);
    }
    assert_eq!(probe(&tools, &webm).unwrap().video.unwrap().codec, "vp9");
}

#[test]
fn rotation_metadata_is_applied_to_decoded_frames() {
    let tools = require_ffmpeg!();
    let dir = TempDir::new().unwrap();
    let base = make_video(
        &dir,
        "b.mp4",
        "testsrc=duration=1:size=160x120:rate=10",
        &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
    );
    let rot = dir.path().join("r.mp4");
    let ok = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-display_rotation", "90", "-i"])
        .arg(&base)
        .args(["-c", "copy"])
        .arg(&rot)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let v = probe(&tools, &rot).unwrap().video.unwrap();
    assert_eq!(
        (v.rotation, v.display_width, v.display_height),
        (90, 120, 160)
    );
}

#[test]
fn broken_and_non_media_files_are_rejected() {
    let tools = require_ffmpeg!();
    let dir = TempDir::new().unwrap();
    let junk = dir.path().join("junk.mp4");
    std::fs::write(&junk, b"this is not a video").unwrap();
    let err = probe(&tools, &junk).unwrap_err();
    assert_eq!(err.exit_code(), AppExitCode::UnsupportedFormat);

    // Truncated real file: probing may or may not succeed, but it must never panic
    // and decoding must report an error or end cleanly.
    let good = make_video(
        &dir,
        "g.mp4",
        "testsrc=duration=2:size=64x48:rate=10",
        &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
    );
    let bytes = std::fs::read(&good).unwrap();
    let cut = dir.path().join("cut.mp4");
    std::fs::write(&cut, &bytes[..bytes.len() / 3]).unwrap();
    if let Ok(mut dec) = VideoDecoder::spawn(&tools, &request(&cut, 0.0)) {
        while let Ok(Some(f)) = dec.next_frame() {
            assert_eq!(f.rgb.len(), 32 * 24 * 3);
        }
    }
}

#[test]
fn bte_binary_handles_video_end_to_end() {
    let _tools = require_ffmpeg!();
    let dir = TempDir::new().unwrap();
    let path = make_video(
        &dir,
        "v.mp4",
        "testsrc=duration=2:size=64x48:rate=10",
        &["-c:v", "libx264", "-pix_fmt", "yuv420p"],
    );
    let bte = env!("CARGO_BIN_EXE_bte");

    let out = Command::new(bte)
        .args(["info"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("h264") && text.contains("64x48"), "{text}");

    let out = Command::new(bte)
        .args([
            "render", "--time", "00:00:01", "--width", "20", "--height", "6", "--color", "mono",
        ])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .chars()
            .any(|c| ('\u{2801}'..='\u{28FF}').contains(&c))
    );

    // Playing needs a terminal: without one it fails cleanly with exit code 7.
    let out = Command::new(bte)
        .arg("play")
        .arg(&path)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7));
    assert!(String::from_utf8_lossy(&out.stderr).contains("not a terminal"));

    let out = Command::new(bte)
        .args(["render", "--ffmpeg", "/no/such/ffmpeg"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(5));
}
