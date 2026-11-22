//! The text context menu: Open Hyperlink and Copy Hyperlink on a link, Set Numbering Value… on a
//! numbered list item, as in Word.

use egui_kittest::kittest::Queryable;
use serde_json::json;
use wordcraft_doc::Pos;

use crate::WordApp;
use crate::table_resize::tests::{screen, steps};

type H = egui_kittest::Harness<'static, WordApp>;

/// The menu item named `label` (menu items' accessible names may end in a space).
fn item<'a>(h: &'a H, label: &'a str) -> egui_kittest::Node<'a> {
    h.get_by(move |n| n.label().is_some_and(|x| x.trim() == label))
}

fn harness(a: WordApp) -> H {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    steps(&mut h, 6);
    h
}

fn has(h: &H, label: &str) -> bool {
    h.query_by(|n| n.label().is_some_and(|x| x.trim() == label)).is_some()
}

/// Right-click at the caret position `at`.
fn right_click(h: &mut H, at: Pos) {
    let c = h.state_mut().session.layout().caret(&at).unwrap();
    let p = screen(h, c.x, c.top + c.height / 2.0);
    h.event(egui::Event::PointerMoved(p));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() });
        h.step();
    }
    steps(h, 2);
}

/// "See this linked phrase now" with "this linked phrase" linked to https://example.org/.
fn linked() -> WordApp {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("See this linked phrase now")), Default::default());
    a.run("select.text", json!({"text": "this linked phrase"})).unwrap();
    a.run("insert.link", json!({"url": "https://example.org/"})).unwrap();
    a.run("caret.set", json!({"pos": {"block": 0, "off": 11}})).unwrap();
    a
}

#[test]
fn a_links_menu_lists_edit_open_copy_and_remove_in_words_order() {
    let mut h = harness(linked());
    right_click(&mut h, Pos::body(0, 11));
    assert!(has(&h, "Edit Hyperlink…") && has(&h, "Remove Hyperlink"), "the link's menu is open");
    let y = |h: &H, label: &str| item(h, label).rect().center().y;
    let ys = ["Edit Hyperlink…", "Open Hyperlink", "Copy Hyperlink", "Remove Hyperlink"].map(|l| y(&h, l));
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "top to bottom: {ys:?}");
}

#[test]
fn a_numbered_item_offers_set_numbering_value_after_continue_numbering() {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("One\nTwo")), Default::default());
    a.run("select.all", json!({})).unwrap();
    a.run("para.numbering", json!({})).unwrap();
    a.run("caret.set", json!({"pos": {"block": 1, "off": 1}})).unwrap();
    let mut h = harness(a);
    right_click(&mut h, Pos::body(1, 1));
    assert!(has(&h, "Continue Numbering"), "the numbered item's menu is open");
    let cont = item(&h, "Continue Numbering").rect().center().y;
    let set = item(&h, "Set Numbering Value…").rect().center().y;
    assert!(cont < set, "Set Numbering Value… comes after Continue Numbering");
    item(&h, "Set Numbering Value…").click();
    steps(&mut h, 3);
    assert!(h.state().dialog.is_some(), "it opens the Set Numbering Value dialog");
}

#[test]
fn plain_text_has_no_link_or_numbering_items() {
    let a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Just some words")), Default::default());
    let mut h = harness(a);
    right_click(&mut h, Pos::body(0, 3));
    assert!(has(&h, "Paragraph…"), "the text menu is open");
    for l in ["Open Hyperlink", "Copy Hyperlink", "Set Numbering Value…"] {
        assert!(!has(&h, l), "{l} only shows where it applies");
    }
}

/// Whether the open menu has an item `label` (its accessible name may add the shortcut).
fn has_item(h: &H, label: &str) -> bool {
    h.query_by(|n| n.label().is_some_and(|x| x.trim() == label || x.starts_with(&format!("{label} ")))).is_some()
}

/// Edit Citation… shows on a CITATION field's menu, above Update Field, and not on other fields.
#[test]
fn edit_citation_is_on_a_citations_menu_only() {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
    a.run("references.sources", json!({"add": {"tag": "Smi06", "kind": "book", "author": "Smith, John", "title": "Rivers", "year": "2006"}}))
        .unwrap();
    a.run("references.citation", json!({"tag": "Smi06"})).unwrap();
    a.run("text.insert", json!({"text": " "})).unwrap();
    a.run("insert.field", json!({"instr": "AUTHOR", "result": "Ada"})).unwrap();
    let mut h = harness(a);
    right_click(&mut h, Pos::body(0, 0));
    assert!(has_item(&h, "Update Field"), "the citation's menu is open");
    assert!(has_item(&h, "Edit Citation…"));
    assert!(item(&h, "Edit Citation…").rect().center().y < h.get_by(|n| n.label().is_some_and(|x| x.starts_with("Update Field"))).rect().center().y);
    h.key_press(egui::Key::Escape);
    steps(&mut h, 2);
    let at = h.state().session.doc.para(wordcraft_doc::StoryRef::Body, &wordcraft_doc::Path::top(0)).unwrap().len();
    right_click(&mut h, Pos::body(0, at));
    assert!(has_item(&h, "Update Field"), "the AUTHOR field's menu is open");
    assert!(!has_item(&h, "Edit Citation…"));
}
