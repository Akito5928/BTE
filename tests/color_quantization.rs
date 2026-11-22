use bte::render::color::{
    ColorDepth, Rgb, color_key, push_background, push_foreground, rgb_to_ansi16, rgb_to_ansi256,
};

#[test]
fn ansi256_primary_and_grey_values() {
    assert_eq!(rgb_to_ansi256(Rgb::new(255, 0, 0)), 196);
    assert_eq!(rgb_to_ansi256(Rgb::new(0, 255, 0)), 46);
    assert_eq!(rgb_to_ansi256(Rgb::new(0, 0, 255)), 21);
    assert_eq!(rgb_to_ansi256(Rgb::new(255, 255, 255)), 231);
    assert_eq!(rgb_to_ansi256(Rgb::new(0, 0, 0)), 16);
    // A dark grey is closer to the grey ramp than to any cube colour...
    assert_eq!(rgb_to_ansi256(Rgb::new(30, 30, 30)), 235);
    // ...while 128 is nearest to the cube's (135,135,135).
    assert_eq!(rgb_to_ansi256(Rgb::new(128, 128, 128)), 102);
}

#[test]
fn ansi256_never_uses_the_system_colours() {
    for r in (0..=255).step_by(15) {
        for g in (0..=255).step_by(15) {
            for b in (0..=255).step_by(15) {
                assert!(rgb_to_ansi256(Rgb::new(r, g, b)) >= 16);
            }
        }
    }
}

#[test]
fn ansi256_is_a_close_approximation() {
    // Re-expanding the palette index must be near the input.
    let level = |i: usize| [0u8, 95, 135, 175, 215, 255][i];
    for (r, g, b) in [(10, 200, 30), (250, 128, 0), (90, 90, 200), (33, 33, 33)] {
        let idx = rgb_to_ansi256(Rgb::new(r, g, b));
        let (pr, pg, pb) = if idx >= 232 {
            let v = 8 + 10 * (idx - 232);
            (v, v, v)
        } else {
            let i = usize::from(idx) - 16;
            (level(i / 36), level((i / 6) % 6), level(i % 6))
        };
        let d = |a: u8, b: u8| (i32::from(a) - i32::from(b)).abs();
        assert!(
            d(r, pr) <= 48 && d(g, pg) <= 48 && d(b, pb) <= 48,
            "{r},{g},{b} -> {idx}"
        );
    }
}

#[test]
fn ansi16_maps_to_the_nearest_standard_colour() {
    assert_eq!(rgb_to_ansi16(Rgb::new(0, 0, 0)), 0);
    assert_eq!(rgb_to_ansi16(Rgb::new(255, 255, 255)), 15);
    assert_eq!(rgb_to_ansi16(Rgb::new(255, 0, 0)), 9);
    assert_eq!(rgb_to_ansi16(Rgb::new(0, 255, 0)), 10);
    assert_eq!(rgb_to_ansi16(Rgb::new(250, 250, 0)), 11);
    assert_eq!(rgb_to_ansi16(Rgb::new(200, 0, 0)), 1);
    assert_eq!(rgb_to_ansi16(Rgb::new(120, 120, 120)), 8);
}

fn fg(depth: ColorDepth, c: Rgb) -> String {
    let mut s = String::new();
    push_foreground(&mut s, depth, c);
    s
}

fn bg(depth: ColorDepth, c: Rgb) -> String {
    let mut s = String::new();
    push_background(&mut s, depth, c);
    s
}

#[test]
fn sequences_per_depth() {
    let red = Rgb::new(255, 0, 0);
    assert_eq!(fg(ColorDepth::TrueColor, red), "\x1b[38;2;255;0;0m");
    assert_eq!(bg(ColorDepth::TrueColor, red), "\x1b[48;2;255;0;0m");
    assert_eq!(fg(ColorDepth::Ansi256, red), "\x1b[38;5;196m");
    assert_eq!(bg(ColorDepth::Ansi256, red), "\x1b[48;5;196m");
    assert_eq!(fg(ColorDepth::Ansi16, red), "\x1b[91m"); // bright red
    assert_eq!(bg(ColorDepth::Ansi16, red), "\x1b[101m");
    assert_eq!(fg(ColorDepth::Ansi16, Rgb::new(200, 0, 0)), "\x1b[31m");
    assert_eq!(bg(ColorDepth::Ansi16, Rgb::new(200, 0, 0)), "\x1b[41m");
    assert_eq!(fg(ColorDepth::Mono, red), "");
    assert_eq!(bg(ColorDepth::Mono, red), "");
}

#[test]
fn colour_keys_collapse_equivalent_colours() {
    let a = Rgb::new(255, 1, 1);
    let b = Rgb::new(254, 0, 0);
    assert_ne!(
        color_key(ColorDepth::TrueColor, a),
        color_key(ColorDepth::TrueColor, b)
    );
    assert_eq!(
        color_key(ColorDepth::Ansi256, a),
        color_key(ColorDepth::Ansi256, b)
    );
    assert_eq!(
        color_key(ColorDepth::Ansi16, a),
        color_key(ColorDepth::Ansi16, b)
    );
    assert_eq!(
        color_key(ColorDepth::Mono, a),
        color_key(ColorDepth::Mono, Rgb::BLACK)
    );
}

#[test]
fn hex_colours_parse() {
    assert_eq!(Rgb::parse("#ff8000"), Ok(Rgb::new(255, 128, 0)));
    assert_eq!(Rgb::parse("FF8000"), Ok(Rgb::new(255, 128, 0)));
    assert_eq!(Rgb::parse("Black"), Ok(Rgb::BLACK));
    assert_eq!(Rgb::parse("white"), Ok(Rgb::WHITE));
    for bad in ["", "#fff", "12345g", "#1234567", "red"] {
        assert!(Rgb::parse(bad).is_err(), "{bad}");
    }
}
