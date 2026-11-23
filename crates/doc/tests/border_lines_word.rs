//! Compound, triple and 3-D borders as Word draws them: each border is a stack of lines across its
//! direction. Measured in Microsoft 365 Word's PDF output at 0.75, 1.5, 3, 4.5 and 6 pt (Word snaps each
//! line to about 0.72 pt steps, so these are the nominal values its PDF rounds).

use wordcraft_doc::props::{Border, BorderLine, BorderShade, BorderStyle, Rgb};

const WIDTHS: [f32; 5] = [0.75, 1.5, 3.0, 4.5, 6.0];

fn border(style: BorderStyle, width: f32, color: Option<Rgb>) -> Border {
    Border { style, width, color, space: 0.0 }
}

/// Word's lines (offset from the band's top/left edge, thickness, shade) for `style` at width `w`.
fn word(style: BorderStyle, w: f32) -> Vec<(f32, f32, BorderShade)> {
    use BorderShade::*;
    use BorderStyle::*;
    let o = if w <= 1.5 { 0.75 } else { 1.5 };
    match style {
        Single => vec![(0.0, w, Own)],
        Double => vec![(0.0, w, Own), (2.0 * w, w, Own)],
        Triple => vec![(0.0, w, Own), (2.0 * w, w, Own), (4.0 * w, w, Own)],
        ThinThickSmallGap => vec![(0.0, w, Own), (w + 0.75, 0.75, Own)],
        ThickThinSmallGap => vec![(0.0, 0.75, Own), (1.5, w, Own)],
        ThinThickThinSmallGap => vec![(0.0, 0.75, Own), (1.5, w, Own), (w + 2.25, 0.75, Own)],
        ThinThickMediumGap => vec![(0.0, w, Own), (1.5 * w, 0.5 * w, Own)],
        ThickThinMediumGap => vec![(0.0, 0.5 * w, Own), (w, w, Own)],
        ThinThickThinMediumGap => vec![(0.0, 0.5 * w, Own), (w, w, Own), (2.5 * w, 0.5 * w, Own)],
        ThinThickLargeGap => vec![(0.0, 1.5, Own), (w + 1.5, 0.75, Own)],
        ThickThinLargeGap => vec![(0.0, 0.75, Own), (w + 0.75, 1.5, Own)],
        ThinThickThinLargeGap => vec![(0.0, 0.75, Own), (w + 0.75, 1.5, Own), (2.0 * w + 2.25, 0.75, Own)],
        ThreeDEmboss => vec![(0.0, o, Light), (o, w, Mid), (o + w, o, Dark)],
        ThreeDEngrave => vec![(0.0, o, Dark), (o, w, Mid), (o + w, o, Light)],
        Inset | Outset => vec![(0.0, w, Own)],
        _ => unreachable!(),
    }
}

const STYLES: [BorderStyle; 16] = [
    BorderStyle::Single,
    BorderStyle::Double,
    BorderStyle::Triple,
    BorderStyle::ThinThickSmallGap,
    BorderStyle::ThickThinSmallGap,
    BorderStyle::ThinThickThinSmallGap,
    BorderStyle::ThinThickMediumGap,
    BorderStyle::ThickThinMediumGap,
    BorderStyle::ThinThickThinMediumGap,
    BorderStyle::ThinThickLargeGap,
    BorderStyle::ThickThinLargeGap,
    BorderStyle::ThinThickThinLargeGap,
    BorderStyle::ThreeDEmboss,
    BorderStyle::ThreeDEngrave,
    BorderStyle::Inset,
    BorderStyle::Outset,
];

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

#[test]
fn each_style_draws_words_lines() {
    for style in STYLES {
        for w in WIDTHS {
            let got: Vec<BorderLine> = border(style, w, None).lines();
            let want = word(style, w);
            assert_eq!(got.len(), want.len(), "{style:?} {w} pt: line count");
            for (g, (off, th, shade)) in got.iter().zip(want) {
                assert!(close(g.offset, off) && close(g.width, th) && g.shade == shade, "{style:?} {w} pt: got {g:?}, Word ({off}, {th}, {shade:?})");
            }
        }
    }
}

#[test]
fn the_band_is_the_whole_stack() {
    for style in STYLES {
        for w in WIDTHS {
            let want = word(style, w).iter().map(|(o, t, _)| o + t).fold(0.0_f32, f32::max);
            let got = border(style, w, None).drawn_width();
            assert!(close(got, want), "{style:?} {w} pt: band {got}, Word {want}");
        }
    }
    // Spot values: triple 1 pt takes 5 pt; thin-thick large gap 3 pt takes 5.25 pt; double keeps 3w.
    assert!(close(border(BorderStyle::Triple, 1.0, None).drawn_width(), 5.0));
    assert!(close(border(BorderStyle::ThinThickLargeGap, 3.0, None).drawn_width(), 5.25));
    assert!(close(border(BorderStyle::Double, 0.75, None).drawn_width(), 2.25));
}

#[test]
fn an_invisible_border_has_no_lines() {
    assert!(border(BorderStyle::None, 3.0, None).lines().is_empty());
    assert!(border(BorderStyle::ThinThickSmallGap, 0.0, None).lines().is_empty());
}

#[test]
fn three_d_shades_follow_the_border_colour() {
    let auto = border(BorderStyle::ThreeDEmboss, 3.0, None);
    assert_eq!(auto.shade_color(BorderShade::Light), Rgb(192, 192, 192));
    assert_eq!(auto.shade_color(BorderShade::Mid), Rgb(96, 96, 96));
    assert_eq!(auto.shade_color(BorderShade::Dark), Rgb(0, 0, 0));
    assert_eq!(auto.shade_color(BorderShade::Own), Rgb(0, 0, 0));
    let red = border(BorderStyle::ThreeDEmboss, 3.0, Some(Rgb(255, 0, 0)));
    assert_eq!(red.shade_color(BorderShade::Light), Rgb(255, 0, 0));
    assert_eq!(red.shade_color(BorderShade::Mid), Rgb(107, 0, 0));
    assert_eq!(red.shade_color(BorderShade::Dark), Rgb(85, 0, 0));
    assert_eq!(red.shade_color(BorderShade::Own), Rgb(255, 0, 0));
}
