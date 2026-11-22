//! Review › Comments › Delete and Review › Compare are menus, as in Word: Delete, Delete All
//! Comments Shown and Delete All Comments in Document; Compare… and Combine….

use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_doc::{Document, Path, Pos, StoryRef};
use wordcraft_engine::{Selection, Session};

fn app_with_two_comments() -> WordApp {
    let mut a = WordApp::new(Session::new(Document::from_text("First paragraph\nSecond paragraph")), crate::Services::default());
    for para in 0..2 {
        a.session.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path::top(para), off: 1 });
        a.run("review.newComment", json!({"text": format!("note {para}")})).unwrap();
    }
    assert_eq!(a.session.doc.comments.len(), 2);
    a
}

fn harness(a: WordApp) -> egui_kittest::Harness<'static, WordApp> {
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1600.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::review::review(app, ui), a);
    h.run_steps(2);
    h
}

/// Opens the Delete menu: the button whose accessible name is its tip, "Delete Comment" (the arrow
/// half of a split button, or the menu button itself).
fn open_delete_menu(h: &mut egui_kittest::Harness<'static, WordApp>) {
    let nodes: Vec<_> = h.query_all_by_label_contains("Delete Comment").collect();
    assert!(!nodes.is_empty(), "the Delete button is there");
    // A split button's arrow is the right-most node with the name.
    nodes.into_iter().max_by(|a, b| a.rect().max.x.total_cmp(&b.rect().max.x)).unwrap().click();
    h.run_steps(2);
}

#[test]
fn the_delete_menu_lists_words_three_items_in_order() {
    let mut h = harness(app_with_two_comments());
    open_delete_menu(&mut h);
    let y = |name: &str| h.query_all_by_label_contains(name).map(|n| n.rect().min.y).fold(f32::NAN, f32::max);
    let all_shown = y("Delete All Comments Shown");
    let all_doc = y("Delete All Comments in Document");
    assert!(all_shown.is_finite() && all_doc.is_finite(), "both whole-document entries are in the menu");
    assert!(all_shown < all_doc, "Shown comes before in Document");
}

#[test]
fn delete_all_comments_in_document_deletes_every_comment_in_one_step() {
    let mut h = harness(app_with_two_comments());
    let depth = h.state().session.undo_depth();
    open_delete_menu(&mut h);
    h.get_by_label_contains("Delete All Comments in Document").click();
    h.run_steps(2);
    assert!(h.state().session.doc.comments.is_empty());
    assert_eq!(h.state().session.undo_depth(), depth + 1);
}

#[test]
fn delete_all_comments_shown_runs_from_the_menu() {
    let mut h = harness(app_with_two_comments());
    open_delete_menu(&mut h);
    h.get_by_label_contains("Delete All Comments Shown").click();
    h.run_steps(2);
    assert!(h.state().session.doc.comments.is_empty(), "All Markup shows both comments");
}

#[test]
fn the_compare_menu_opens_compare_and_combine() {
    for (item, dialog) in [("Combine…", "combine"), ("Compare…", "compare")] {
        let a = WordApp::new(Session::new(Document::from_text("Original text.")), crate::Services::default());
        let mut h = harness(a);
        h.get_by_label("Compare").click();
        h.run_steps(2);
        h.get_by_label_contains(item).click();
        h.run_steps(2);
        assert_eq!(h.state().dialog.as_ref().map(crate::dialogs::Dialog::name), Some(dialog), "{item}");
    }
}
