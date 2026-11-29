//! RTF shapes keep their kind and are kept without text (#7427). `shapeType` is the MSOSPT number
//! ([MS-ODRAW] 2.4.24): 1 rectangle, 2 rounded rectangle, 3 oval, 4 diamond. Measured in Word
//! (Microsoft 365, 2026-11-29): a text-less red 320 x 252 pt rectangle with `\shpwr1` and no
//! `\shprslt` is drawn, and the text after it starts right under it.

use super::*;
use wordcraft_doc::fill::Fill;
use wordcraft_doc::para::{InlineObject, ShapeKind, Wrap};
use wordcraft_doc::props::Rgb;

/// `{\shp}` with the given `shapeType`, optional text and optional `\shprslt` fallback.
fn shp(spt: u32, text: Option<&str>, rslt: Option<&str>) -> String {
    let txt = text.map(|t| format!(r"{{\shptxt \pard {t}\par}}")).unwrap_or_default();
    let rslt = rslt.map(|r| format!(r"{{\shprslt {r}}}")).unwrap_or_default();
    format!(
        r"{{\shp{{\*\shpinst\shpleft0\shptop0\shpright6400\shpbottom5040\shpbxcolumn\shpbypara\shpwr1\shpwrk0\shpfblwtxt0\shpz0\shplid1025{{\sp{{\sn shapeType}}{{\sv {spt}}}}}{{\sp{{\sn fFilled}}{{\sv 1}}}}{{\sp{{\sn fillColor}}{{\sv 255}}}}{txt}}}{rslt}}}"
    )
}

/// The shapes of the first paragraph of `Before\par <shape>AFTER\par`, and that paragraph's text.
fn shapes(shape: &str) -> (Vec<(ShapeKind, f32, f32, Option<Fill>, Wrap)>, String) {
    let source = format!(r"{{\rtf1\ansi\deff0{{\fonttbl{{\f0\fmodern Courier New;}}}}\f0\fs24 Before\par {shape}AFTER\par}}");
    let d = import(source.as_bytes()).expect("opens");
    let para = d.body[1].as_para().expect("a paragraph");
    let got = para
        .objects
        .iter()
        .filter_map(|o| match o {
            InlineObject::Shape { kind, w, h, fill, float, .. } => Some((*kind, *w, *h, fill.clone(), float.wrap)),
            _ => None,
        })
        .collect();
    (got, para.text.trim_start_matches('\u{fffc}').to_string())
}

#[test]
fn a_rectangle_without_text_is_kept() {
    let (got, text) = shapes(&shp(1, None, None));
    assert_eq!(got, [(ShapeKind::Rectangle, 320.0, 252.0, Some(Fill::solid(Rgb(255, 0, 0))), Wrap::TopAndBottom)]);
    assert_eq!(text, "AFTER");
}

#[test]
fn a_shape_without_text_skips_its_fallback() {
    let (got, text) = shapes(&shp(1, None, Some("FALLBACK")));
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(text, "AFTER");
}

#[test]
fn an_oval_is_an_oval() {
    for text in [None, Some("label")] {
        let (got, _) = shapes(&shp(3, text, None));
        assert_eq!(got.iter().map(|s| s.0).collect::<Vec<_>>(), [ShapeKind::Ellipse], "text {text:?}");
    }
}

#[test]
fn other_presets_take_their_kind() {
    for (spt, kind) in [(2, ShapeKind::RoundedRectangle), (4, wordcraft_doc::preset::legacy_preset_kind(4).unwrap())] {
        let (got, _) = shapes(&shp(spt, Some("x"), None));
        assert_eq!(got.iter().map(|s| s.0).collect::<Vec<_>>(), [kind], "shapeType {spt}");
    }
}

#[test]
fn a_text_box_stays_a_text_box() {
    let (got, _) = shapes(&shp(202, Some("boxed"), None));
    assert_eq!(got.iter().map(|s| s.0).collect::<Vec<_>>(), [ShapeKind::TextBox]);
}
