//! Click and Type (#4246, from storytold/wordcraft#5831): double-clicking empty page space below
//! the last line adds the paragraphs needed to reach it, in the document's Click and Type style,
//! and puts the caret there, as in Word.

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::styles::{Style, StyleKind};
use wordcraft_doc::{Document, Pos, StoryRef};
use wordcraft_layout::hit::page_lines;

use crate::Session;

fn s() -> Session {
    Session::new(Document::new())
}

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// Double-click near the bottom of the last page's body.
fn click_near_bottom(s: &mut Session) {
    let l = s.layout();
    let page = l.pages.len() - 1;
    let body = l.pages[page].body;
    run(s, "caret.clickAndType", json!({"page": page, "x": body.x + 10.0, "y": body.bottom() - 10.0}));
}

fn added_style(s: &Session) -> Option<String> {
    s.doc.body.last().and_then(|b| b.as_para()).and_then(|p| p.props.style.clone())
}

/// Double-clicking empty page space adds the paragraphs needed to reach it, in one undo step; the
/// caret lands on the page that was clicked.
#[test]
fn click_and_type_adds_paragraphs_below_the_last_line() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "Top"}));
    let before = s.doc.body.len();
    click_near_bottom(&mut s);
    assert!(s.doc.body.len() > before, "added paragraphs: {} -> {}", before, s.doc.body.len());
    assert_eq!(s.sel.focus.story, StoryRef::Body);
    assert_eq!(s.sel.focus.path.0, [s.doc.body.len() as u32 - 1], "nothing is left below the caret");
    assert_eq!(s.doc.body[0].as_para().map(|p| p.text.as_str()), Some("Top"));
    assert!(s.undo(), "one undo step takes the empty paragraphs back");
    assert_eq!(s.doc.body.len(), before);
    assert_eq!(s.doc.body[0].as_para().map(|p| p.text.as_str()), Some("Top"));
}

/// A double-click on an existing line keeps the ordinary line behaviour and adds nothing.
#[test]
fn click_and_type_on_a_line_adds_nothing() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "Hello"}));
    let l = s.layout();
    let line = page_lines(&l.pages[0], StoryRef::Body).into_iter().next().expect("one line");
    let before = s.doc.body.len();
    run(&mut s, "caret.clickAndType", json!({"page": 0, "x": line.left + 1.0, "y": (line.top + line.bottom) / 2.0}));
    assert_eq!(s.doc.body.len(), before);
    assert_eq!(s.sel.focus.path.0, [0]);
    assert_eq!(s.sel.focus.story, StoryRef::Body);
}

/// Only Print and Web Layout have Click and Type.
#[test]
fn click_and_type_is_refused_in_draft() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "Top"}));
    run(&mut s, "view.draft", json!({}));
    let before = s.doc.body.len();
    let l = s.layout();
    let body = l.pages[0].body;
    assert!(s.run("caret.clickAndType", &json!({"page": 0, "x": body.x + 10.0, "y": body.bottom() - 10.0})).is_err());
    assert_eq!(s.doc.body.len(), before);
}

/// The old caret may sit in a content control's placeholder; Click and Type must not clear that
/// placeholder while adding paragraphs at the end of the body.
#[test]
fn click_and_type_keeps_a_placeholder_control_outside_the_click() {
    let mut s = s();
    run(&mut s, "developer.richText", json!({"tag": "name"}));
    let showing = |s: &Session| s.doc.control_ranges(StoryRef::Body).first().is_some_and(|r| r.control.showing_placeholder);
    assert!(showing(&s), "setup: the control shows its placeholder");
    let before = s.doc.body.len();
    click_near_bottom(&mut s);
    assert!(s.doc.body.len() > before, "added paragraphs");
    assert!(showing(&s), "the placeholder control is unchanged");
}

/// Click and Type appends plain paragraphs, not the AutoFormat/AutoCorrect that Enter would
/// apply to the last paragraph.
#[test]
fn click_and_type_below_a_sample_formula_does_not_generate_text() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "=lorem(1)"}));
    let before = s.doc.body.len();
    click_near_bottom(&mut s);
    assert!(s.doc.body.len() > before, "added paragraphs");
    assert_eq!(s.doc.body[0].as_para().map(|p| p.text.as_str()), Some("=lorem(1)"));
}

#[test]
fn click_and_type_below_a_word_does_not_autocorrect_it() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "teh"}));
    let before = s.doc.body.len();
    click_near_bottom(&mut s);
    assert!(s.doc.body.len() > before, "added paragraphs");
    assert_eq!(s.doc.body[0].as_para().map(|p| p.text.as_str()), Some("teh"));
}

/// Click and Type after an empty list item adds a paragraph in the Click and Type style, not
/// another list item.
#[test]
fn click_and_type_after_an_empty_list_item_uses_the_click_and_type_style() {
    let mut s = s();
    run(&mut s, "para.bullets", json!({}));
    assert!(s.doc.para_at(&Pos::body(0, 0)).and_then(|p| p.props.numbering).is_some(), "setup: an empty list item");
    let l = s.layout();
    let page = l.pages.len() - 1;
    let body = l.pages[page].body;
    let line = page_lines(&l.pages[page], StoryRef::Body).into_iter().last().expect("a line");
    let y = line.bottom + (line.bottom - line.top).max(1.0) * 0.4;
    let before = s.doc.body.len();
    run(&mut s, "caret.clickAndType", json!({"page": page, "x": body.x + 10.0, "y": y}));
    assert!(s.doc.body.len() > before, "one paragraph is added below the empty list item");
    let added = s.doc.body.last().and_then(|b| b.as_para()).expect("the added paragraph");
    assert_eq!(added.props.style.as_deref(), Some("Normal"));
    assert!(added.props.numbering.is_none(), "no inherited numbering");
    assert!(added.props.borders.is_none(), "no inherited borders");
    assert!(added.props.shading.is_none(), "no inherited shading");
}

/// A tall last line does not leave the caret above the click.
#[test]
fn click_and_type_below_a_title_reaches_the_click() {
    let mut s = s();
    run(&mut s, "text.insert", json!({"text": "Tall"}));
    run(&mut s, "para.style", json!({"style": "Title"}));
    let before = s.doc.body.len();
    click_near_bottom(&mut s);
    assert!(s.doc.body.len() > before, "paragraphs are added to reach the click");
    let l = s.layout();
    assert!(l.caret(&s.sel.focus).is_some(), "the caret has a place on the page");
}

/// Empty space inside a table cell is still cell space, not the page below the table.
#[test]
fn click_and_type_inside_a_table_cell_adds_nothing() {
    let mut s = s();
    run(&mut s, "document.setText", json!({"text": "A\tB"}));
    run(&mut s, "select.all", json!({}));
    run(&mut s, "table.fromText", json!({}));
    let l = s.layout();
    let cell = l.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            wordcraft_layout::Placed::Cell { rect, row: 0, cell: 0, .. } => Some(*rect),
            _ => None,
        })
        .expect("a cell");
    let line = page_lines(&l.pages[0], StoryRef::Body).into_iter().find(|line| line.path.cell().is_some()).expect("a cell line");
    let y = (line.bottom + cell.y + cell.h) / 2.0;
    assert!(y > line.bottom && y < cell.y + cell.h, "test needs empty cell space");
    let before = s.doc.body.len();
    run(&mut s, "caret.clickAndType", json!({"page": 0, "x": line.left + 1.0, "y": y}));
    assert_eq!(s.doc.body.len(), before, "the cell click must not append paragraphs");
    assert!(s.sel.focus.path.cell().is_some(), "the caret stays in the cell: {:?}", s.sel.focus);
}

/// A file's `w:clickAndTypeStyle` names the style of the paragraphs Click and Type adds.
#[test]
fn click_and_type_uses_the_files_click_and_type_style() {
    let mut d = Document::from_text("Top");
    Arc::make_mut(&mut d.styles).upsert(Style { id: "BodyText".into(), name: "Body Text".into(), kind: StyleKind::Paragraph, ..Default::default() });
    d.settings.click_and_type_style = Some("BodyText".into());
    let bytes = wordcraft_docx::write(&d).expect("write");
    let mut s = Session::new(wordcraft_docx::read(&bytes).expect("read"));
    assert_eq!(s.doc.settings.click_and_type_style.as_deref(), Some("BodyText"), "setup: the setting is read");
    let before = s.doc.body.len();
    click_near_bottom(&mut s);
    assert!(s.doc.body.len() > before, "added paragraphs");
    for b in &s.doc.body[before..] {
        assert_eq!(b.as_para().and_then(|p| p.props.style.as_deref()), Some("BodyText"));
    }
}

/// Without a Click and Type style the added paragraphs take the default paragraph style, by its
/// `w:default` flag, not by the id `Normal` (German Word calls it `Standard`).
#[test]
fn click_and_type_uses_the_default_paragraph_style_whatever_its_id() {
    let mut d = Document::from_text("Oben");
    Arc::make_mut(&mut d.styles).upsert(Style { id: "Standard".into(), name: "Standard".into(), kind: StyleKind::Paragraph, default: true, ..Default::default() });
    let mut s = Session::new(d);
    click_near_bottom(&mut s);
    assert_eq!(added_style(&s).as_deref(), Some("Standard"));
}
