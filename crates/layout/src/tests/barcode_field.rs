//! A DISPLAYBARCODE field is laid out as one inline object the size of its symbol's box and drawn
//! black on white (the display list the screen, print and PDF all draw); a code that can't be
//! drawn shows Word's error text in bold.

use crate::*;
use wordcraft_doc::Pos;
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::props::Rgb;

fn doc_with(instr: &str) -> Document {
    let mut d = Document::from_text("ab");
    let field = InlineObject::Field {
        instr: instr.into(),
        result: String::new(),
        locked: false,
        dirty: false,
        code: false,
        form: String::new(),
        code_paras: None,
    };
    d.insert_object(&Pos::body(0, 1), field, &Default::default()).unwrap();
    d
}

/// Filled rectangles of `color` on page 1.
fn fills(items: &[display::Draw], color: Rgb) -> Vec<wordcraft_geom::Rect> {
    items
        .iter()
        .filter_map(|i| match i {
            display::Draw::Shape { rect, fill: Some(display::Paint::Solid(c, _)), .. } if *c == color => Some(*rect),
            _ => None,
        })
        .collect()
}

#[test]
fn a_displaybarcode_field_is_an_inline_symbol_of_its_box_size() {
    let instr = r#"DISPLAYBARCODE "490123456789" JAN13 \t"#;
    let d = doc_with(instr);
    let l = super::lay(&d);
    let items = display::page_display(&d, &l.pages[0], &Default::default());
    let sym = crate::barcode_draw::barcode_symbol(r#""490123456789" JAN13 \t"#).unwrap();
    let boxes = fills(&items, Rgb::WHITE);
    let bg = boxes.iter().find(|r| (r.w - sym.width_pt).abs() < 0.01 && (r.h - sym.height_pt).abs() < 0.01);
    let bg = bg.unwrap_or_else(|| panic!("a white box of the symbol's size: {boxes:?}"));
    let bars = fills(&items, Rgb::BLACK);
    assert_eq!(bars.len(), sym.bars.len(), "every bar drawn");
    assert!(bars.iter().all(|b| b.x >= bg.x && b.right() <= bg.right() && b.y >= bg.y && b.bottom() <= bg.bottom()), "bars inside the box");
    // It stands on the line between "a" and "b": "b" starts past it, on the box's bottom edge.
    // Each drawn glyph: (its text, x, baseline), and each run's text.
    let mut glyphs: Vec<(String, f32, f32)> = Vec::new();
    let mut runs: Vec<String> = Vec::new();
    for i in &items {
        if let display::Draw::Glyphs { text, glyphs: gs, ranges, .. } = i {
            runs.push(text.clone());
            glyphs.extend(gs.iter().zip(ranges).map(|(g, r)| (text.get(r.clone()).unwrap_or("").to_string(), g.1, g.2)));
        }
    }
    let b = glyphs.iter().find(|g| g.0 == "b").unwrap_or_else(|| panic!("{glyphs:?}"));
    assert!(b.1 >= bg.right() - 0.01, "the text after it starts past the symbol: {b:?} {bg:?}");
    assert!((b.2 - bg.bottom()).abs() < 0.5, "the symbol stands on the baseline: {b:?} {bg:?}");
    assert!(runs.iter().any(|t| t == "901234"), "the digits under the bars are drawn: {runs:?}");
}

#[test]
fn a_barcode_that_cant_be_drawn_shows_words_error_in_bold() {
    let d = doc_with(r#"DISPLAYBARCODE "abc" JAN13"#);
    let l = super::lay(&d);
    let items = display::page_display(&d, &l.pages[0], &Default::default());
    assert!(fills(&items, Rgb::BLACK).is_empty(), "no bars");
    let text: String = items.iter().filter_map(|i| if let display::Draw::Glyphs { text, .. } = i { Some(text.as_str()) } else { None }).collect();
    assert!(text.contains("Data length is not supported by current type."), "{text}");
    let pl = l.pages[0]
        .items
        .iter()
        .find_map(|i| match i {
            Placed::Lines { story: StoryRef::Body, para, .. } => Some(para),
            _ => None,
        })
        .expect("a paragraph");
    let bold = pl.clusters.iter().filter(|c| c.start == 1).all(|c| pl.styles.get(c.style as usize).is_some_and(|s| s.rc.bold));
    assert!(bold, "the error text is bold");
}
