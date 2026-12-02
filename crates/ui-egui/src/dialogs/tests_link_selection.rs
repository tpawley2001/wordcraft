//! #8286: Insert › Link on a selection that can't be shown as one line of text (several paragraphs,
//! a line break) shows `<<Selection in Document>>`, read-only, and links the selection as it is.

use super::*;
use wordcraft_doc::{Pos, StoryRef};
use wordcraft_engine::Session;

fn app_with(text: &str) -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::from_text(text)), crate::Services::default())
}

fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

/// Opens Insert › Link with Ctrl+K and returns its Text to display and whether it is read-only;
/// with `url`, then types that address and presses OK.
fn link_dialog(a: &mut WordApp, url: Option<&str>) -> (String, bool) {
    let ctx = egui::Context::default();
    let frame = |a: &mut WordApp, events: Vec<egui::Event>| {
        ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            a.logic(ui.ctx());
            a.ui(ui);
        })
        .drop_without_applying_deltas();
    };
    for _ in 0..3 {
        frame(a, Vec::new());
    }
    frame(a, vec![key(egui::Key::K, egui::Modifiers::COMMAND)]);
    for _ in 0..2 {
        frame(a, Vec::new());
    }
    let Some(Dialog::Link { text, fixed_text, .. }) = &a.dialog else { panic!("no Link dialog") };
    let shown = (text.clone(), *fixed_text);
    if let Some(url) = url {
        frame(a, vec![egui::Event::Paste(url.into())]);
        frame(a, vec![key(egui::Key::Enter, egui::Modifiers::NONE)]);
        frame(a, Vec::new());
        assert!(a.dialog.is_none(), "OK closes the dialog");
    }
    shown
}

fn link_at(a: &WordApp, pos: Pos) -> Option<String> {
    a.session.doc.para_at(&pos).and_then(|p| p.props_of_char(pos.off).link.clone())
}

#[test]
fn two_paragraphs_show_the_placeholder_and_keep_their_text() {
    let mut a = app_with("Alpha\nBeta");
    a.run("select.all", json!({})).unwrap();
    let before = a.session.doc.plain_text(StoryRef::Body);
    let (text, fixed) = link_dialog(&mut a, Some("https://a.example"));
    assert_eq!((text.as_str(), fixed), ("<<Selection in Document>>", true));
    assert_eq!(a.session.doc.plain_text(StoryRef::Body), before, "the selection keeps its text");
    for pos in [Pos::body(0, 0), Pos::body(1, 0)] {
        assert!(link_at(&a, pos.clone()).is_some_and(|u| u.contains("a.example")), "linked at {pos:?}");
    }
}

#[test]
fn a_line_break_shows_the_placeholder_and_keeps_the_text() {
    let mut a = app_with("");
    a.run("text.insert", json!({"text": "Before"})).unwrap();
    a.run("text.lineBreak", json!({})).unwrap();
    a.run("text.insert", json!({"text": "after"})).unwrap();
    a.run("select.all", json!({})).unwrap();
    let before = a.session.doc.plain_text(StoryRef::Body);
    let (text, fixed) = link_dialog(&mut a, Some("https://a.example"));
    assert_eq!((text.as_str(), fixed), ("<<Selection in Document>>", true));
    assert_eq!(a.session.doc.plain_text(StoryRef::Body), before, "the selection keeps its text");
    assert!(link_at(&a, Pos::body(0, 0)).is_some_and(|u| u.contains("a.example")));
    assert!(link_at(&a, Pos::body(0, "Before\na".len())).is_some_and(|u| u.contains("a.example")));
}

#[test]
fn one_word_and_a_caret_keep_an_editable_text_box() {
    let mut a = app_with("See Kiln here");
    a.run("select.text", json!({"text": "Kiln"})).unwrap();
    assert_eq!(link_dialog(&mut a, None), ("Kiln".to_string(), false));

    let mut a = app_with("See Kiln here");
    a.session.sel = wordcraft_engine::Selection::caret(Pos::body(0, 4));
    assert_eq!(link_dialog(&mut a, None), (String::new(), false));
}
