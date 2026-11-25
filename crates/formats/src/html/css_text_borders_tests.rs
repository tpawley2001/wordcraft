//! CSS letter spacing, small caps, baseline shifts and borders on HTML import (#7134, #7135).
//! Expected values: Microsoft 365 Word opening these HTML files and saving them as DOCX (11-24):
//! `letter-spacing` -> character spacing (em on the 12pt HTML default size), `font-variant:small-caps`,
//! `vertical-align:<length>` -> raised/lowered position, `border*` + `padding*` on a paragraph ->
//! paragraph borders with the padding as their space, on a span -> a character border (space = padding).
//! Word snaps a border's width to its own widths (1/4, 1/2, 3/4, 1, 1.5, 2.25, 3, 4.5, 6 pt; the nearest,
//! ties up) and a CSS `double` border's width is the whole double line, so each of Word's lines is a third.

use wordcraft_doc::props::{BorderStyle, Rgb};
use wordcraft_doc::{CharProps, Document, Paragraph};

fn paras(d: &Document) -> Vec<&Paragraph> {
    d.body.iter().filter_map(|b| b.as_para()).collect()
}

/// The props of the first character of `word` in the document.
fn props_of<'a>(d: &'a Document, word: &str) -> &'a CharProps {
    for p in paras(d) {
        let text = p.plain_text();
        if let Some(at) = text.find(word) {
            return p.props_of_char(at);
        }
    }
    panic!("no {word:?}")
}

fn rgb(hex: u32) -> Option<Rgb> {
    Some(Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8))
}

#[test]
fn letter_spacing_small_caps_and_baseline_shift() {
    let d = crate::html::import(
        r#"<html><body><p>A <span style="letter-spacing:2pt">spaced</span> <span style="font-variant:small-caps">smallcaps</span> <span style="vertical-align:3pt">raised</span> <span style="vertical-align:super">sup</span></p><p>X <span style="letter-spacing:-1pt">tight</span> <span style="vertical-align:-2pt">lowered</span> <span style="font-variant:small-caps;letter-spacing:0.5em">em</span> <span style="letter-spacing:normal">plain</span></p></body></html>"#,
    );
    // (word, spacing pt, small caps, position pt) as Word saved them (w:spacing 40/-20/120, w:position 6/-4)
    let cases: [(&str, Option<f32>, Option<bool>, Option<f32>); 7] = [
        ("spaced", Some(2.0), None, None),
        ("smallcaps", None, Some(true), None),
        ("raised", None, None, Some(3.0)),
        ("tight", Some(-1.0), None, None),
        ("lowered", None, None, Some(-2.0)),
        ("em", Some(6.0), Some(true), None),
        ("plain", None, None, None),
    ];
    for (word, spacing, small_caps, position) in cases {
        let p = props_of(&d, word);
        assert_eq!(p.spacing.filter(|s| *s != 0.0), spacing, "{word} spacing");
        assert_eq!(p.small_caps.filter(|v| *v), small_caps, "{word} small caps");
        assert_eq!(p.position.filter(|s| *s != 0.0), position, "{word} position");
    }
    // `super` stays a superscript, not a position.
    let sup = props_of(&d, "sup");
    assert!(sup.vert_align.is_some() && sup.position.is_none_or(|v| v == 0.0), "{sup:?}");
}

#[test]
fn paragraph_borders_take_padding_as_space() {
    let d = crate::html::import(
        r#"<html><body><p style="border:1pt solid #ff0000;padding:4pt">Para border</p><p style="border-top:3px double #00ff00;border-bottom:2pt dashed black;padding-top:2pt;padding-bottom:10pt">Two borders</p></body></html>"#,
    );
    let ps = paras(&d);
    let b = ps[0].props.borders.as_ref().expect("borders");
    for side in [b.top, b.left, b.bottom, b.right] {
        let s = side.expect("all four sides");
        assert_eq!((s.style, s.color), (BorderStyle::Single, rgb(0xFF0000)));
        assert!((s.width - 1.0).abs() < 0.01 && (s.space - 4.0).abs() < 0.01, "{s:?}");
    }
    let b = ps[1].props.borders.as_ref().expect("borders");
    assert!(b.left.is_none() && b.right.is_none(), "{b:?}");
    let top = b.top.expect("top");
    // 3px = 2.25pt for the whole double line: Word's double of 0.75pt lines (w:sz 6).
    assert_eq!((top.style, top.color), (BorderStyle::Double, rgb(0x00FF00)));
    assert!((top.width - 0.75).abs() < 0.01 && (top.space - 2.0).abs() < 0.01, "{top:?}");
    let bottom = b.bottom.expect("bottom");
    // 2pt snaps to Word's 2.25pt (w:sz 18).
    assert_eq!((bottom.style, bottom.color), (BorderStyle::Dashed, rgb(0x000000)));
    assert!((bottom.width - 2.25).abs() < 0.01 && (bottom.space - 10.0).abs() < 0.01, "{bottom:?}");
}

#[test]
fn character_borders_take_padding_as_space() {
    let d = crate::html::import(
        r#"<html><body><p>Run <span style="border:1pt solid blue">boxed</span> end <span style="border:2pt dotted #ff0000;padding:3pt">dotted</span> tail</p></body></html>"#,
    );
    let boxed = props_of(&d, "boxed").border.expect("border");
    assert_eq!((boxed.style, boxed.color), (BorderStyle::Single, rgb(0x0000FF)));
    assert!((boxed.width - 1.0).abs() < 0.01 && boxed.space.abs() < 0.01, "{boxed:?}");
    let dotted = props_of(&d, "dotted").border.expect("border");
    assert_eq!((dotted.style, dotted.color), (BorderStyle::Dotted, rgb(0xFF0000)));
    assert!((dotted.width - 2.25).abs() < 0.01 && (dotted.space - 3.0).abs() < 0.01, "{dotted:?}");
    assert!(props_of(&d, "end").border.is_none() && props_of(&d, "tail").border.is_none());
}

#[test]
fn hostile_values_stay_in_range() {
    let d = crate::html::import(
        r#"<html><body><p style="border:1e30pt solid red;padding:1e30pt">a</p><p><span style="letter-spacing:1e30pt;vertical-align:-1e30pt;border:-5pt solid red">b</span> <span style="letter-spacing:NaNpt;vertical-align:calc(1px)">c</span></p></body></html>"#,
    );
    for w in ["a", "b", "c"] {
        let p = props_of(&d, w);
        assert!(p.spacing.is_none_or(|v| v.is_finite() && v.abs() <= 1584.0), "{w}: {p:?}");
        assert!(p.position.is_none_or(|v| v.is_finite() && v.abs() <= 1584.0), "{w}: {p:?}");
        if let Some(b) = p.border {
            assert!(b.width.is_finite() && (0.0..=6.0).contains(&b.width) && b.space.is_finite() && (0.0..=31.0).contains(&b.space), "{w}: {b:?}");
        }
    }
    if let Some(b) = paras(&d)[0].props.borders.as_ref().and_then(|b| b.top) {
        assert!(b.width <= 6.0 && b.space <= 31.0, "{b:?}");
    }
}
