//! Glow Variations (Shape Effects › Glow, Text Effects › Glow): Word's grid of theme accents × 5, 8, 11
//! and 18 pt, each 60% transparent.

use wordcraft_doc::Rgb;
use wordcraft_doc::effects::{GLOW_VARIATION_SIZES, Glow, glow_variation_tip};

#[test]
fn rows_are_five_eight_eleven_eighteen_points() {
    assert_eq!(GLOW_VARIATION_SIZES, [5.0, 8.0, 11.0, 18.0]);
}

#[test]
fn a_variation_is_its_colour_and_size_sixty_percent_transparent() {
    let accent = Rgb(0x4E, 0xA7, 0x2E);
    for size in GLOW_VARIATION_SIZES {
        let g = Glow::variation(accent, size);
        assert_eq!(g.color, accent);
        assert_eq!(g.size, size);
        assert_eq!(g.transparency, 60.0);
        assert!((g.opacity() - 0.4).abs() < 1e-6);
    }
}

#[test]
fn variation_survives_sanitizing() {
    let g = Glow::variation(Rgb(1, 2, 3), 18.0);
    assert_eq!(g, g.sanitized());
}

#[test]
fn tooltips_name_the_size_and_accent() {
    assert_eq!(glow_variation_tip(5.0, 1), "Glow: 5 point; Accent color 1");
    assert_eq!(glow_variation_tip(8.0, 2), "Glow: 8 point; Accent color 2");
    assert_eq!(glow_variation_tip(11.0, 3), "Glow: 11 point; Accent color 3");
    assert_eq!(glow_variation_tip(18.0, 6), "Glow: 18 point; Accent color 6");
}
