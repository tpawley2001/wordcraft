//! The text context menu's Open Hyperlink and Copy Hyperlink: following and copying a link
//! without changing the document.

use std::cell::RefCell;
use std::rc::Rc;

use egui_kittest::kittest::Queryable;
use serde_json::json;
use wordcraft_doc::Pos;

use crate::WordApp;
use crate::table_resize::tests::{screen, steps};

type H = egui_kittest::Harness<'static, WordApp>;

/// A harness that keeps every frame's copied text in `copied`.
fn harness(a: WordApp, copied: Rc<RefCell<Vec<String>>>) -> H {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        move |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
            ctx.output(|o| {
                copied.borrow_mut().extend(o.commands.iter().filter_map(|c| match c {
                    egui::OutputCommand::CopyText(t) => Some(t.clone()),
                    _ => None,
                }))
            });
        },
        a,
    );
    steps(&mut h, 6);
    h
}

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

fn click_item(h: &mut H, label: &str) {
    h.get_by(|n| n.label().is_some_and(|x| x.trim() == label)).click();
    steps(h, 3);
}

#[test]
fn open_hyperlink_follows_a_bookmark_link_like_ctrl_click() {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("Alpha beta gamma\nSee here")), Default::default());
    a.run("select.text", json!({"text": "beta"})).unwrap();
    a.run("insert.bookmark", json!({"name": "Spot"})).unwrap();
    a.run("select.text", json!({"text": "here"})).unwrap();
    a.run("insert.link", json!({"url": "#Spot"})).unwrap();
    a.run("caret.set", json!({"pos": {"block": 1, "off": 6}})).unwrap();
    let doc = a.session.doc.clone();
    let mut h = harness(a, Rc::default());
    right_click(&mut h, Pos::body(1, 6));
    click_item(&mut h, "Open Hyperlink");
    let s = &h.state().session;
    let (start, _) = wordcraft_engine::cmd::insert::bookmark_range(&s.doc, "Spot").unwrap();
    assert_eq!(s.sel.focus, start, "the caret goes to the bookmark's start");
    assert!(s.sel.is_collapsed(), "and doesn't select");
    assert!(s.doc == doc, "the document is unchanged");
}

#[test]
fn copy_hyperlink_puts_the_address_on_the_clipboard_and_leaves_the_document() {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text("See this linked phrase now")), Default::default());
    a.run("select.text", json!({"text": "this linked phrase"})).unwrap();
    a.run("insert.link", json!({"url": "https://example.org/"})).unwrap();
    a.run("caret.set", json!({"pos": {"block": 0, "off": 11}})).unwrap();
    let (doc, undo) = (a.session.doc.clone(), a.session.undo_depth());
    let copied = Rc::<RefCell<Vec<String>>>::default();
    let mut h = harness(a, copied.clone());
    right_click(&mut h, Pos::body(0, 11));
    copied.borrow_mut().clear();
    click_item(&mut h, "Copy Hyperlink");
    assert!(copied.borrow().iter().any(|t| t == "https://example.org/"), "copied: {:?}", copied.borrow());
    assert!(h.state().session.doc == doc, "the document is unchanged");
    assert_eq!(h.state().session.undo_depth(), undo, "nothing to undo");
}
