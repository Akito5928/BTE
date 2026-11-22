use bte::render::color::{Rgb, background_sequence, foreground_sequence, reset_sequence};

#[test]
fn black() {
    let c = Rgb::new(0, 0, 0);
    assert_eq!(foreground_sequence(c), "\x1b[38;2;0;0;0m");
    assert_eq!(background_sequence(c), "\x1b[48;2;0;0;0m");
    assert_eq!(c, Rgb::BLACK);
}

#[test]
fn white() {
    let c = Rgb::new(255, 255, 255);
    assert_eq!(foreground_sequence(c), "\x1b[38;2;255;255;255m");
    assert_eq!(background_sequence(c), "\x1b[48;2;255;255;255m");
    assert_eq!(c, Rgb::WHITE);
}

#[test]
fn primary_colors() {
    assert_eq!(
        foreground_sequence(Rgb::new(255, 0, 0)),
        "\x1b[38;2;255;0;0m"
    );
    assert_eq!(
        foreground_sequence(Rgb::new(0, 255, 0)),
        "\x1b[38;2;0;255;0m"
    );
    assert_eq!(
        foreground_sequence(Rgb::new(0, 0, 255)),
        "\x1b[38;2;0;0;255m"
    );
    assert_eq!(
        background_sequence(Rgb::new(255, 0, 0)),
        "\x1b[48;2;255;0;0m"
    );
    assert_eq!(
        background_sequence(Rgb::new(0, 255, 0)),
        "\x1b[48;2;0;255;0m"
    );
    assert_eq!(
        background_sequence(Rgb::new(0, 0, 255)),
        "\x1b[48;2;0;0;255m"
    );
}

#[test]
fn channels_are_not_swapped_or_padded() {
    assert_eq!(
        foreground_sequence(Rgb::new(1, 22, 133)),
        "\x1b[38;2;1;22;133m"
    );
    assert_eq!(
        background_sequence(Rgb::new(133, 22, 1)),
        "\x1b[48;2;133;22;1m"
    );
}

#[test]
fn foreground_and_background_differ_only_in_selector() {
    for (r, g, b) in [(0, 0, 0), (12, 34, 56), (255, 128, 0), (255, 255, 255)] {
        let c = Rgb::new(r, g, b);
        let fg = foreground_sequence(c);
        let bg = background_sequence(c);
        assert_ne!(fg, bg);
        assert_eq!(fg.replacen("[38;", "[48;", 1), bg);
    }
}

#[test]
fn reset() {
    assert_eq!(reset_sequence(), "\x1b[0m");
}

#[test]
fn every_channel_value_is_formatted_exactly() {
    for v in 0u16..=255 {
        let v = v as u8;
        assert_eq!(
            foreground_sequence(Rgb::new(v, v, v)),
            format!("\x1b[38;2;{v};{v};{v}m")
        );
    }
}
