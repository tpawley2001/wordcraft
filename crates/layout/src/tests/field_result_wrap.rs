//! A field whose result is longer than the line (a legacy text form field holding a paragraph of
//! text) wraps at spaces like the surrounding text and stays inside the margins, as Word lays it
//! out (#5838). A result that fits keeps today's single-piece layout.
use crate::display::{DisplayOptions, Draw, page_display};
use crate::*;
use wordcraft_doc::Pos;
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::props::CharProps;

fn text_field(result: &str) -> InlineObject {
    let tx = r#"<w:ffData><w:name w:val="Text1"/><w:textInput/></w:ffData>"#;
    InlineObject::Field {
        instr: "FORMTEXT".into(),
        result: result.into(),
        locked: false,
        dirty: false,
        code: false,
        form: tx.into(),
        code_paras: None,
    }
}

/// "Title: <FORMTEXT result> end".
fn doc(result: &str) -> Document {
    let mut d = Document::from_text("Title:  end");
    d.insert_object(&Pos::body(0, 7), text_field(result), &CharProps::default()).unwrap();
    d
}

fn draws(d: &Document) -> Vec<Draw> {
    crate::test_fonts();
    let l = layout(d, &mut LayoutCache::new(), &LayoutOptions::default());
    assert_eq!(l.pages.len(), 1, "fixture fits one page");
    page_display(d, &l.pages[0], &DisplayOptions::default())
}

/// Every glyph as (x, baseline y).
fn glyphs(items: &[Draw]) -> Vec<(f32, f32)> {
    items
        .iter()
        .flat_map(|d| match d {
            Draw::Glyphs { glyphs, .. } => glyphs.iter().map(|g| (g.1, g.2)).collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect()
}

fn baselines(g: &[(f32, f32)]) -> Vec<f32> {
    let mut ys: Vec<f32> = Vec::new();
    for &(_, y) in g {
        if !ys.iter().any(|v| (v - y).abs() < 0.5) {
            ys.push(y);
        }
    }
    ys
}

fn long_answer() -> String {
    // 60 words of 5-6 letters: about 360 characters, several lines at any default page width.
    let words = ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot"];
    (0..60).map(|i| words[i % words.len()]).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_long_field_result_wraps_onto_several_lines() {
    let d = doc(&long_answer());
    let g = glyphs(&draws(&d));
    let lines = baselines(&g);
    assert!(lines.len() >= 3, "a 360-character result needs at least 3 lines, got baselines {lines:?}");
}

#[test]
fn a_long_field_result_stays_inside_the_margins() {
    let d = doc(&long_answer());
    let right = d.last_section.page_w - d.last_section.margin_right;
    let g = glyphs(&draws(&d));
    let over: Vec<_> = g.iter().filter(|(x, _)| *x > right + 0.5).collect();
    assert!(over.is_empty(), "no glyph starts right of the right margin {right}: {over:?}");
}

#[test]
fn a_short_field_result_stays_on_one_line() {
    let d = doc("Alice Smith");
    let g = glyphs(&draws(&d));
    assert_eq!(baselines(&g).len(), 1, "Title: Alice Smith end fits one line");
}
