//! Click and Type on the canvas (#4246, from storytold/wordcraft#5831): a double-click in empty
//! page space below the last line places the caret there; one beside a line still selects a word.

use super::*;
use egui::{Event, PointerButton};

fn harness(text: &str, height: f32) -> egui_kittest::Harness<'static, WordApp> {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::from_text(text)), Default::default());
    a.run("view.commentsPane", json!({"value": false})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, height)).with_step_dt(1.0 / 60.0).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    for _ in 0..6 {
        h.step();
    }
    h
}

fn double_click(h: &mut egui_kittest::Harness<'_, WordApp>, at: Pos2) {
    h.event(Event::PointerMoved(at));
    for _ in 0..2 {
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: Default::default() });
        h.step();
        h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: Default::default() });
        h.step();
    }
    for _ in 0..40 {
        h.step();
    }
}

/// Double-clicking empty space below the last line adds the paragraphs needed to reach the click
/// and leaves a collapsed caret there, not a word selection.
#[test]
fn double_click_empty_page_space_adds_lines_and_places_the_caret() {
    let mut h = harness("Top", 2200.0);
    let before = h.state().session.doc.body.len();
    let page = h.state_mut().session.layout().pages[0].clone();
    let at = page_to_screen(h.state_mut(), 0, page.body.x + 20.0, page.body.bottom() - 20.0).expect("empty page space on screen");
    double_click(&mut h, at);
    assert!(h.state().session.doc.body.len() > before, "empty paragraphs were added");
    assert_eq!(h.state().session.sel.focus.story, StoryRef::Body);
    assert!(h.state().session.sel.focus.path.0.first().is_some_and(|i| *i > 0), "the caret is below the text: {:?}", h.state().session.sel.focus);
    assert!(h.state().session.sel.is_collapsed(), "a caret, not a word selection");
    assert_eq!(h.state_mut().session.layout().caret(&h.state().session.sel.focus).map(|c| c.page), Some(0));
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(h.state().session.doc.body.len(), before, "one undo takes the added lines back");
}

/// A double-click beside a line is word selection, not Click and Type.
#[test]
fn double_click_beside_a_line_selects_a_word() {
    let mut h = harness("Alpha beta", 900.0);
    let (x, y) = {
        let page = h.state_mut().session.layout().pages[0].clone();
        let line = wordcraft_layout::hit::page_lines(&page, StoryRef::Body).into_iter().next().expect("a line");
        (line.right + 5.0, (line.top + line.bottom) / 2.0)
    };
    let before = h.state().session.doc.body.len();
    let at = page_to_screen(h.state_mut(), 0, x, y).expect("beside the line on screen");
    double_click(&mut h, at);
    assert_eq!(h.state().session.doc.body.len(), before, "nothing added");
    assert!(!h.state().session.sel.is_collapsed(), "the word is selected: {:?}", h.state().session.sel);
    assert_eq!(h.state().session.selected_text(), "beta");
}
