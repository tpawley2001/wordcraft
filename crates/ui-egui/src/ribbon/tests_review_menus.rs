//! Review › Comments › Delete and Review › Compare are menus, as in Word: Delete, Delete All
//! Comments Shown and Delete All Comments in Document; Compare… and Combine….

use super::*;
use egui_kittest::kittest::{NodeT, Queryable};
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

/// #7818: Delete All Resolved Comments follows the whole-document deletes and takes only the
/// resolved comments.
#[test]
fn delete_all_resolved_comments_runs_from_the_menu() {
    let mut a = app_with_two_comments();
    let first = a.session.doc.comments.keys().next().copied().unwrap();
    a.run("review.resolveComment", json!({"id": first, "value": true})).unwrap();
    let mut h = harness(a);
    open_delete_menu(&mut h);
    let y = |name: &str| h.query_all_by_label_contains(name).map(|n| n.rect().min.y).fold(f32::NAN, f32::max);
    let (all_doc, resolved) = (y("Delete All Comments in Document"), y("Delete All Resolved Comments"));
    assert!(resolved.is_finite() && all_doc < resolved, "Resolved comes after in Document");
    h.get_by_label_contains("Delete All Resolved Comments").click();
    h.run_steps(2);
    let left: Vec<u32> = h.state().session.doc.comments.keys().copied().collect();
    assert_eq!(left.len(), 1, "the open comment stays");
    assert!(!left.contains(&first), "the resolved comment is gone");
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

/// Review › Compare › Show Source Documents: opens the submenu and returns the y of each item.
fn open_sources_menu(h: &mut egui_kittest::Harness<'static, WordApp>) -> Vec<f32> {
    h.get_by_label("Compare").click();
    h.run_steps(2);
    h.get_by_label("Show Source Documents").click();
    h.run_steps(2);
    ["Hide Source Documents", "Show Original", "Show Revised", "Show Both"].iter().map(|item| h.get_by_label(item).rect().min.y).collect()
}

#[test]
fn show_source_documents_lists_words_four_choices_in_order() {
    let mut s = Session::new(Document::from_text("One."));
    s.run("review.compare", &json!({"text": "Two."})).unwrap();
    let mut h = harness(WordApp::new(s, crate::Services::default()));
    let ys = open_sources_menu(&mut h);
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "Hide, Original, Revised, Both from the top: {ys:?}");
    assert!(!h.get_by_label("Show Original").accesskit_node().is_disabled());
    h.get_by_label("Show Original").click();
    h.run_steps(2);
    assert_eq!(h.state().session.sources_shown, wordcraft_engine::compare_sources::SourcesShown::Original);
}

#[test]
fn show_source_documents_is_off_for_a_plain_document() {
    let mut h = harness(WordApp::new(Session::new(Document::from_text("Plain.")), crate::Services::default()));
    open_sources_menu(&mut h);
    for item in ["Hide Source Documents", "Show Original", "Show Revised", "Show Both"] {
        assert!(h.get_by_label(item).accesskit_node().is_disabled(), "{item}");
    }
}

#[test]
fn the_document_area_shows_the_sources_beside_the_compared_document() {
    let mut s = Session::new(Document::from_text("One."));
    s.run("review.compare", &json!({"text": "Two."})).unwrap();
    s.run("review.showSourceDocuments", &json!({"show": "original"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        WordApp::new(s, crate::Services::default()),
    );
    h.run_steps(4);
    let caption = h.query_all_by_label_contains("Original Document (").find(|n| n.accesskit_node().role() == egui::accesskit::Role::Label);
    assert!(caption.is_some_and(|c| c.rect().min.x > 1440.0 / 2.0), "the caption shows, in a column on the right");
    assert!(h.query_by_label_contains("Revised Document (").is_none(), "Show Original shows only the original");
    // The page beside it is drawn, not just its caption.
    assert!(h.query_by_label_contains("page 1").is_some());
    // Hiding the sources gives the document its whole width back.
    h.state_mut().session.run("review.showSourceDocuments", &json!({"show": "none"})).unwrap();
    h.run_steps(2);
    assert!(h.query_by_label_contains("Original Document (").is_none());
}
