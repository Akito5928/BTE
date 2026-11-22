use std::io::Cursor;
use std::path::{Path, PathBuf};

use bte::error::{AppExitCode, BteError};
use bte::media::image::{flatten_alpha, load_image};
use bte::render::color::Rgb;
use image::{ImageFormat, Rgba, RgbaImage};
use tempfile::TempDir;

fn save(dir: &TempDir, name: &str, img: &RgbaImage, format: ImageFormat) -> PathBuf {
    let path = dir.path().join(name);
    let dynamic = image::DynamicImage::ImageRgba8(img.clone());
    match format {
        // JPEG has no alpha channel.
        ImageFormat::Jpeg => dynamic.to_rgb8().save_with_format(&path, format).unwrap(),
        _ => dynamic.save_with_format(&path, format).unwrap(),
    }
    path
}

fn sample() -> RgbaImage {
    RgbaImage::from_fn(8, 4, |x, y| {
        Rgba([(x * 30) as u8, (y * 60) as u8, 100, 255])
    })
}

#[test]
fn png_bmp_and_gif_round_trip() {
    let dir = TempDir::new().unwrap();
    let img = sample();
    for (name, format) in [("a.png", ImageFormat::Png), ("a.bmp", ImageFormat::Bmp)] {
        let loaded = load_image(&save(&dir, name, &img, format)).unwrap();
        assert_eq!(loaded.dimensions(), (8, 4), "{name}");
        assert_eq!(loaded.get_pixel(3, 2).0, img.get_pixel(3, 2).0, "{name}");
    }
    let gif = load_image(&save(&dir, "a.gif", &img, ImageFormat::Gif)).unwrap();
    assert_eq!(gif.dimensions(), (8, 4));
}

#[test]
fn jpeg_and_webp_load() {
    let dir = TempDir::new().unwrap();
    let img = sample();
    let jpeg = load_image(&save(&dir, "a.jpg", &img, ImageFormat::Jpeg)).unwrap();
    assert_eq!(jpeg.dimensions(), (8, 4));
    let webp = load_image(&save(&dir, "a.webp", &img, ImageFormat::WebP)).unwrap();
    assert_eq!(webp.dimensions(), (8, 4));
}

#[test]
fn format_is_detected_from_content_not_extension() {
    let dir = TempDir::new().unwrap();
    let path = save(&dir, "really_png.jpg", &sample(), ImageFormat::Png);
    assert_eq!(load_image(&path).unwrap().dimensions(), (8, 4));
}

/// Inserts a minimal EXIF APP1 segment carrying only the Orientation tag.
fn with_exif_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"MM\x00\x2a\x00\x00\x00\x08"); // big endian, IFD at 8
    tiff.extend_from_slice(&1u16.to_be_bytes()); // one entry
    tiff.extend_from_slice(&0x0112u16.to_be_bytes()); // Orientation
    tiff.extend_from_slice(&3u16.to_be_bytes()); // SHORT
    tiff.extend_from_slice(&1u32.to_be_bytes()); // count
    tiff.extend_from_slice(&orientation.to_be_bytes());
    tiff.extend_from_slice(&[0, 0]); // value padding
    tiff.extend_from_slice(&0u32.to_be_bytes()); // no next IFD

    let mut payload = b"Exif\0\0".to_vec();
    payload.extend_from_slice(&tiff);
    let mut segment = vec![0xFF, 0xE1];
    segment.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    segment.extend_from_slice(&payload);

    let mut out = jpeg[..2].to_vec(); // SOI
    out.extend_from_slice(&segment);
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn jpeg_bytes(img: &RgbaImage) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img.clone())
        .to_rgb8()
        .write_to(&mut buf, ImageFormat::Jpeg)
        .unwrap();
    buf.into_inner()
}

#[test]
fn exif_orientation_is_applied() {
    let dir = TempDir::new().unwrap();
    // 8x4 image, left half red, right half blue.
    let img = RgbaImage::from_fn(8, 4, |x, _| {
        if x < 4 {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    let plain = jpeg_bytes(&img);

    let write = |name: &str, bytes: &[u8]| -> PathBuf {
        let p = dir.path().join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    };

    // No EXIF: unchanged.
    let a = load_image(&write("plain.jpg", &plain)).unwrap();
    assert_eq!(a.dimensions(), (8, 4));

    // Orientation 1: unchanged.
    let b = load_image(&write("o1.jpg", &with_exif_orientation(&plain, 1))).unwrap();
    assert_eq!(b.dimensions(), (8, 4));

    // Orientation 6: rotate 90 degrees clockwise -> 4x8, red ends up on top.
    let c = load_image(&write("o6.jpg", &with_exif_orientation(&plain, 6))).unwrap();
    assert_eq!(c.dimensions(), (4, 8));
    let top = c.get_pixel(2, 1).0;
    let bottom = c.get_pixel(2, 6).0;
    assert!(
        top[0] > 200 && top[2] < 80,
        "top should be red, got {top:?}"
    );
    assert!(
        bottom[2] > 200 && bottom[0] < 80,
        "bottom should be blue, got {bottom:?}"
    );

    // Orientation 3: rotate 180 degrees -> red moves to the right.
    let d = load_image(&write("o3.jpg", &with_exif_orientation(&plain, 3))).unwrap();
    assert_eq!(d.dimensions(), (8, 4));
    assert!(d.get_pixel(6, 1).0[0] > 200);
    assert!(d.get_pixel(1, 1).0[2] > 200);
}

#[test]
fn alpha_is_composited_over_the_background() {
    let mut img = RgbaImage::new(3, 1);
    img.put_pixel(0, 0, Rgba([255, 0, 0, 255])); // opaque
    img.put_pixel(1, 0, Rgba([255, 0, 0, 0])); // transparent
    img.put_pixel(2, 0, Rgba([255, 255, 255, 128])); // half transparent

    let on_black = flatten_alpha(&img, Rgb::BLACK);
    assert_eq!(on_black.get_pixel(0, 0).0, [255, 0, 0]);
    assert_eq!(on_black.get_pixel(1, 0).0, [0, 0, 0]);
    assert_eq!(on_black.get_pixel(2, 0).0, [128, 128, 128]);

    let on_blue = flatten_alpha(&img, Rgb::new(0, 0, 255));
    assert_eq!(on_blue.get_pixel(0, 0).0, [255, 0, 0]);
    assert_eq!(on_blue.get_pixel(1, 0).0, [0, 0, 255]);
    assert_eq!(on_blue.get_pixel(2, 0).0, [128, 128, 255]);
}

#[test]
fn transparent_png_round_trips_through_load_and_flatten() {
    let dir = TempDir::new().unwrap();
    let mut img = RgbaImage::new(2, 1);
    img.put_pixel(0, 0, Rgba([10, 20, 30, 255]));
    img.put_pixel(1, 0, Rgba([10, 20, 30, 0]));
    let loaded = load_image(&save(&dir, "t.png", &img, ImageFormat::Png)).unwrap();
    let flat = flatten_alpha(&loaded, Rgb::WHITE);
    assert_eq!(flat.get_pixel(0, 0).0, [10, 20, 30]);
    assert_eq!(flat.get_pixel(1, 0).0, [255, 255, 255]);
}

fn write_bytes(dir: &TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn exit_code(path: &Path) -> AppExitCode {
    load_image(path).unwrap_err().exit_code()
}

#[test]
fn unrecognised_files_are_unsupported_format() {
    let dir = TempDir::new().unwrap();
    assert_eq!(
        exit_code(&write_bytes(&dir, "a.txt", b"hello world")),
        AppExitCode::UnsupportedFormat
    );
    // No recognisable header: only the extension says "png", so it is
    // treated as a (broken) PNG rather than an unknown format.
    assert_eq!(
        exit_code(&write_bytes(&dir, "empty.png", b"")),
        AppExitCode::DecodeFailed
    );
    assert_eq!(
        exit_code(&write_bytes(&dir, "empty.dat", b"")),
        AppExitCode::UnsupportedFormat
    );
    // An MP4 "ftyp" header is not an image.
    let mp4 = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom";
    assert_eq!(
        exit_code(&write_bytes(&dir, "clip.mp4", mp4)),
        AppExitCode::UnsupportedFormat
    );
}

#[test]
fn truncated_image_is_a_decode_error() {
    let dir = TempDir::new().unwrap();
    let mut buf = Cursor::new(Vec::new());
    sample().write_to(&mut buf, ImageFormat::Png).unwrap();
    let bytes = buf.into_inner();
    let broken = write_bytes(&dir, "broken.png", &bytes[..bytes.len() / 2]);
    let err = load_image(&broken).unwrap_err();
    assert!(matches!(err, BteError::Decode { .. }), "{err}");
    assert_eq!(err.exit_code(), AppExitCode::DecodeFailed);
    assert!(err.to_string().contains("broken.png"));
}

#[test]
fn missing_file_is_an_input_error() {
    let err = load_image(Path::new("definitely/not/here.png")).unwrap_err();
    assert!(matches!(err, BteError::InputFile { .. }));
    assert_eq!(err.exit_code(), AppExitCode::InputFile);
}
