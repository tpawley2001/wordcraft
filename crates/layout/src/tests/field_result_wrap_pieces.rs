//! A field result wrapped over several lines (#5838) still acts as one field on every line: Form
//! Field Shading lies behind each of its lines, the drawn text holds the whole result, and the
//! caret before and after the field sits at its first and last line.
use crate::display::{DisplayOptions, Draw, page_display};
use crate::fields::FIELD_SHADING;
use crate::*;
use wordcraft_doc::Pos;
use wordcraft_doc::para::InlineObject;
use wordcraft_doc::props::CharProps;

/// "Title: <FORMTEXT with a long result> end"; the field is at offset 7.
fn doc(result: &str) -> Document {
    let tx = r#"<w:ffData><w:name w:val="Text1"/><w:textInput/></w:ffData>"#;
    let f = InlineObject::Field {
        instr: "FORMTEXT".into(),
        result: result.into(),
        locked: false,
        dirty: false,
        code: false,
        form: tx.into(),
        code_paras: None,
    };
    let mut d = Document::from_text("Title:  end");
    d.insert_object(&Pos::body(0, 7), f, &CharProps::default()).unwrap();
    d
}

fn long_answer() -> String {
    ["alpha", "bravo", "charlie", "delta", "echo", "foxtrot"].iter().cycle().take(60).copied().collect::<Vec<_>>().join(" ")
}

fn lay(d: &Document) -> DocLayout {
    crate::test_fonts();
    layout(d, &mut LayoutCache::new(), &LayoutOptions::default())
}

#[test]
fn every_line_of_a_wrapped_form_field_is_on_grey() {
    let d = doc(&long_answer());
    let l = lay(&d);
    let items = page_display(&d, &l.pages[0], &DisplayOptions { form_field_shading: true, ..Default::default() });
    let greys: Vec<wordcraft_geom::Rect> = items
        .iter()
        .filter_map(|it| match it {
            Draw::Fill { rect, color, .. } if *color == FIELD_SHADING => Some(*rect),
            _ => None,
        })
        .collect();
    let glyphs: Vec<(f32, f32)> = items
        .iter()
        .filter_map(|it| match it {
            Draw::Glyphs { glyphs, text, .. } if text.contains("charlie") => Some(glyphs.iter().map(|g| (g.1, g.2)).collect::<Vec<_>>()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(greys.len() >= 3, "a grey fill behind each line of the field: {greys:?}");
    let on_grey = |&(x, y): &(f32, f32)| greys.iter().any(|r| x >= r.x - 0.01 && x < r.x + r.w && y >= r.y && y <= r.y + r.h);
    let bare: Vec<_> = glyphs.iter().filter(|g| !on_grey(g)).collect();
    assert!(!glyphs.is_empty() && bare.is_empty(), "every glyph of the result sits on grey: {bare:?}");
}

#[test]
fn the_drawn_text_holds_the_whole_wrapped_result() {
    let d = doc(&long_answer());
    let l = lay(&d);
    let text: String = page_display(&d, &l.pages[0], &DisplayOptions::default())
        .iter()
        .filter_map(|it| match it {
            Draw::Glyphs { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    let squash = |s: &str| s.split_whitespace().collect::<String>();
    assert!(squash(&text).contains(&squash(&long_answer())), "the text layer reads the whole result: {text}");
}

#[test]
fn the_caret_before_and_after_a_wrapped_field_is_on_its_first_and_last_line() {
    let d = doc(&long_answer());
    let l = lay(&d);
    let caret = |off| l.caret(&Pos::body(0, off)).unwrap();
    let (title, before, after) = (caret(0), caret(7), caret(10));
    assert!((before.top - title.top).abs() < 0.5, "before the field: the first line {before:?} {title:?}");
    assert!(before.x > title.x, "after \"Title: \" {before:?}");
    assert!(after.top > before.top + 2.0 * before.height, "after the field: its last line, below {after:?} {before:?}");
}
