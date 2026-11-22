//! Mailings › Insert Merge Field is a split button, as in Word: the main half opens the dialog,
//! the arrow lists the recipient list's fields and inserts the one clicked.

use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::Session;

fn harness(with_recipients: bool) -> egui_kittest::Harness<'static, WordApp> {
    let mut a = WordApp::new(Session::new(Document::from_text("Dear ")), crate::Services::default());
    a.run("caret.docEnd", json!({})).unwrap();
    if with_recipients {
        a.run("mailings.recipients", json!({"csv": "Name,City\nAda,London"})).unwrap();
        a.dialog = None;
    }
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1800.0, 400.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::mailings::mailings(app, ui), a);
    h.run_steps(2);
    h
}

/// The nodes named "Insert Merge Field": the arrow is the right-most (or lowest, for a big split).
fn halves(h: &egui_kittest::Harness<'static, WordApp>) -> (egui::Rect, egui::Rect) {
    let rects: Vec<egui::Rect> = h.query_all_by_label_contains("Insert Merge").map(|n| n.rect()).collect();
    assert!(rects.len() >= 2, "Insert Merge Field is a split button: {rects:?}");
    let key = |r: &egui::Rect| r.max.x + r.max.y;
    let arrow = *rects.iter().max_by(|a, b| key(a).total_cmp(&key(b))).unwrap();
    let main = *rects.iter().min_by(|a, b| key(a).total_cmp(&key(b))).unwrap();
    (main, arrow)
}

fn click_at(h: &mut egui_kittest::Harness<'static, WordApp>, r: egui::Rect) {
    let node = h.query_all_by_label_contains("Insert Merge").find(|n| n.rect() == r).unwrap();
    node.click();
    h.run_steps(2);
}

fn open_arrow(h: &mut egui_kittest::Harness<'static, WordApp>) {
    let (_, arrow) = halves(h);
    click_at(h, arrow);
}

#[test]
fn merge_field_menu_lists_the_recipient_fields_in_order() {
    let mut h = harness(true);
    open_arrow(&mut h);
    let y = |name: &str| h.query_all_by_label(name).map(|n| n.rect().min.y).fold(f32::NAN, f32::max);
    let (name, city) = (y("Name"), y("City"));
    assert!(name.is_finite() && city.is_finite(), "both fields are menu items");
    assert!(name < city, "the list's column order");
}

#[test]
fn merge_field_menu_item_inserts_that_field() {
    let mut h = harness(true);
    open_arrow(&mut h);
    h.get_by_label("City").click();
    h.run_steps(2);
    let text = h.state().session.doc.plain_text(StoryRef::Body);
    assert!(text.contains("«City»"), "{text:?}");
    assert!(h.state().dialog.is_none(), "a field item inserts directly");
}

#[test]
fn merge_field_main_half_still_opens_the_dialog() {
    let mut h = harness(true);
    let (main, _) = halves(&h);
    click_at(&mut h, main);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::InsertMergeField { .. })));
}

#[test]
fn merge_field_menu_without_recipients_shows_the_hint() {
    let mut h = harness(false);
    open_arrow(&mut h);
    assert!(h.query_all_by_label_contains("Select recipients first").next().is_some());
    assert!(h.query_all_by_label("City").next().is_none());
}
