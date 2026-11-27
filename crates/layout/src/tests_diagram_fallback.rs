//! SmartArt and chart labels in a script their font lacks share one fallback face for the whole
//! graphic, matching the primary font's serif or sans style (#5672, from storytold/wordcraft#5852).
//! Synthetic fonts: copies of the bundled Source Sans 3 whose last cmap group is moved onto
//! unassigned code points, so the expected face is known on every machine.

use super::*;
use std::sync::Arc;
use wordcraft_doc::Pos;
use wordcraft_doc::graphic::{Graphic, GraphicItem, GraphicKind, TextAlign};
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::props::Rgb;

fn lay(doc: &Document) -> DocLayout {
    layout(doc, &mut LayoutCache::new(), &LayoutOptions::default())
}

fn flat(draws: Vec<display::Draw>) -> Vec<display::Draw> {
    draws.into_iter().flat_map(|x| if let display::Draw::Figure { draws, .. } = x { draws } else { vec![x] }).collect()
}

/// The bundled Source Sans 3 patched so its last cmap group (U+1F916) maps `first..=last`,
/// named `family`.
fn diagram_test_font(family: &str, first: u32, last: u32) -> (Vec<u8>, String) {
    let mut data = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/SourceSans3-Regular.ttf")).unwrap();
    let from = [0x0001_F916_u32.to_be_bytes(); 2].concat();
    let to = [first.to_be_bytes(), last.to_be_bytes()].concat();
    let mut patched = 0;
    while let Some(at) = data.windows(from.len()).position(|w| w == from) {
        data[at..at + to.len()].copy_from_slice(&to);
        patched += 1;
    }
    assert!(patched > 0);
    (data, family.to_string())
}

/// Removes the test's document fonts from the global database when the test ends.
struct CleanupDocumentFonts<'a>(&'a wordcraft_fonts::FontDb, &'static [&'static str]);

impl Drop for CleanupDocumentFonts<'_> {
    fn drop(&mut self) {
        self.0.remove_document_fonts(self.1);
    }
}

/// The glyph draws of a page holding one diagram made of `labels` (text, font).
fn diagram_runs(labels: &[(&str, Option<&str>)]) -> Vec<(String, String)> {
    let items = labels
        .iter()
        .enumerate()
        .map(|(i, (label, font))| GraphicItem::Text {
            rect: [0.0, (i as f32) * 30.0, 100.0, 20.0],
            text: (*label).into(),
            size: 12.0,
            color: Rgb::BLACK,
            bold: false,
            align: TextAlign::Center,
            font: font.map(str::to_string),
            rotation: 0.0,
        })
        .collect();
    let graphic = Graphic { kind: GraphicKind::Diagram, items, ..Default::default() };
    let obj = InlineObject::Graphic { w: 300.0, h: 200.0, alt: String::new(), float: Default::default(), graphic: Arc::new(graphic) };
    let mut d = Document::from_text("Diagram");
    d.insert_object(&Pos::body(0, 0), obj, &Default::default()).unwrap();
    flat(display::page_display(&d, &lay(&d).pages[0], &Default::default()))
        .into_iter()
        .filter_map(|x| if let display::Draw::Glyphs { face, text, .. } = x { Some((text, face.family.clone())) } else { None })
        .collect()
}

#[test]
fn smart_art_diagram_cjk_labels_keep_one_fallback_face_matching_the_primary_style() {
    crate::test_fonts();
    let db = wordcraft_fonts::FontDb::global();
    const TEST_FONTS: &[&str] = &["DiagBothMincho", "DiagBothGothic", "DiagOnlySymbol"];
    let _cleanup = CleanupDocumentFonts(db, TEST_FONTS);
    db.add_document_fonts(vec![
        diagram_test_font("DiagBothMincho", 0x3FF21, 0x3FF22),
        diagram_test_font("DiagBothGothic", 0x3FF21, 0x3FF22),
        diagram_test_font("DiagOnlySymbol", 0xF0129, 0xF0129),
    ]);
    let labels = ["\u{3FF21} \u{F0129}", "\u{3FF22}", "\u{F0129}"];
    let cjk = |t: &str| t.contains('\u{3FF21}') || t.contains('\u{3FF22}');

    // A sans diagram (Source Sans 3) draws both CJK labels in the sans face.
    let sans = diagram_runs(&labels.map(|l| (l, Some("Source Sans 3"))));
    let sans_cjk: Vec<_> = sans.iter().filter(|(t, _)| cjk(t)).collect();
    assert_eq!(sans_cjk.len(), 2, "both CJK labels drawn: {sans:?}");
    for (t, family) in &sans_cjk {
        assert_eq!(family, "DiagBothGothic", "CJK label {t:?} in a sans diagram");
    }
    // The symbol only DiagOnlySymbol has is still drawn in it, beside CJK and alone.
    let sans_sym: Vec<_> = sans.iter().filter(|(t, _)| t.contains('\u{F0129}')).collect();
    assert_eq!(sans_sym.len(), 2, "symbol drawn in both nodes: {sans:?}");
    for (_, family) in &sans_sym {
        assert_eq!(family, "DiagOnlySymbol");
    }

    // A serif diagram (Source Serif 4) draws both CJK labels in the serif face.
    let serif = diagram_runs(&labels.map(|l| (l, Some("Source Serif 4"))));
    let serif_cjk: Vec<_> = serif.iter().filter(|(t, _)| cjk(t)).collect();
    assert_eq!(serif_cjk.len(), 2, "both CJK labels drawn: {serif:?}");
    for (t, family) in &serif_cjk {
        assert_eq!(family, "DiagBothMincho", "CJK label {t:?} in a serif diagram");
    }
}

#[test]
fn mixed_font_diagram_later_labels_use_the_shared_covering_face() {
    crate::test_fonts();
    let db = wordcraft_fonts::FontDb::global();
    const TEST_FONTS: &[&str] = &["DiagPartAGothic", "DiagPartBGothic", "DiagWholeGothic"];
    let _cleanup = CleanupDocumentFonts(db, TEST_FONTS);
    db.add_document_fonts(vec![
        diagram_test_font("DiagPartAGothic", 0x3FF11, 0x3FF11),
        diagram_test_font("DiagPartBGothic", 0x3FF12, 0x3FF12),
        diagram_test_font("DiagWholeGothic", 0x3FF11, 0x3FF12),
    ]);
    let runs = diagram_runs(&[("\u{3FF11}", Some("DiagWholeGothic")), ("\u{3FF11}", Some("Source Sans 3")), ("\u{3FF12}", Some("Source Sans 3"))]);
    let cjk: Vec<_> = runs.iter().filter(|(t, _)| t.contains('\u{3FF11}') || t.contains('\u{3FF12}')).collect();
    assert_eq!(cjk.len(), 3, "all three labels drawn: {runs:?}");
    for (t, family) in &cjk {
        assert_eq!(family, "DiagWholeGothic", "label {t:?} should use the shared diagram fallback face");
    }
}
