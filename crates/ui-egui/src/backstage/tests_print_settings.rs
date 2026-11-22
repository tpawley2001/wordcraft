//! File › Print: the document's Paper size and Margins pickers and the Page Setup link, as in
//! Word. They change the document, as Layout › Size and Layout › Margins do.

use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::dialogs::Dialog;
use crate::{Services, WordApp};

fn print_page(a: WordApp) -> egui_kittest::Harness<'static, WordApp> {
    let mut a = a;
    a.run("ui.backstage", json!({"value": true, "page": "print"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(4);
    h
}

fn new_app() -> WordApp {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Services::default());
    a.run("text.insert", json!({"text": "Dear reader"})).unwrap();
    a
}

fn margins(a: &WordApp) -> [f32; 4] {
    let x = wordcraft_engine::cmd::page::sect(&a.session);
    [x.margin_top, x.margin_bottom, x.margin_left, x.margin_right]
}

/// Picks the menu entry `item` from the Print page's menu button `button`.
fn pick(h: &mut egui_kittest::Harness<'static, WordApp>, button: &str, item: &str) {
    h.get_by_label(button).click();
    h.run_steps(4);
    h.get_by_label(item).click();
    h.run_steps(4);
}

/// Layout › Margins' Narrow item, named with its margin.
fn narrow() -> String {
    crate::i18n::fmt("Narrow  {size} all", &[("size", &crate::options::length(36.0))])
}

#[test]
fn print_page_shows_paper_size_and_margins_of_the_document() {
    let h = print_page(new_app());
    h.get_by_label("Letter");
    h.get_by_label("Normal Margins");
    h.get_by_label("Page Setup");
}

#[test]
fn picking_narrow_margins_on_the_print_page_changes_the_document() {
    let mut h = print_page(new_app());
    pick(&mut h, "Normal Margins", &narrow());
    assert!(h.state().ui.backstage, "still on the Print page");
    assert!(margins(h.state()).iter().all(|m| (m - 36.0).abs() < 0.01), "{:?}", margins(h.state()));
    h.get_by_label("Narrow Margins");
    h.state_mut().run("edit.undo", json!({})).unwrap();
    assert!(margins(h.state()).iter().all(|m| (m - 72.0).abs() < 0.01), "one undo: {:?}", margins(h.state()));
}

#[test]
fn picking_a4_on_the_print_page_changes_the_paper() {
    let mut h = print_page(new_app());
    let a4 = crate::i18n::fmt(
        "{paper}   {width} × {height}",
        &[("paper", "A4"), ("width", &crate::options::length(595.28)), ("height", &crate::options::length(841.89))],
    );
    pick(&mut h, "Letter", &a4);
    let x = wordcraft_engine::cmd::page::sect(&h.state().session);
    assert!((x.page_w - 595.3).abs() < 0.1 && (x.page_h - 841.9).abs() < 0.1, "{} × {}", x.page_w, x.page_h);
    h.get_by_label("A4");
}

#[test]
fn custom_margins_read_custom_margins() {
    let mut a = new_app();
    a.run("layout.margins", json!({"top": 50.0, "bottom": 50.0, "left": 50.0, "right": 50.0})).unwrap();
    let h = print_page(a);
    h.get_by_label("Custom Margins");
}

#[test]
fn page_setup_link_opens_page_setup() {
    let mut h = print_page(new_app());
    h.get_by_label("Page Setup").click();
    h.run_steps(4);
    assert!(matches!(h.state().dialog, Some(Dialog::PageSetup { .. })));
}

#[test]
fn changing_margins_relays_out_the_preview() {
    let mut a = new_app();
    let line = "The quick brown fox jumps over the lazy dog, and then it runs back again across the field. ".repeat(3);
    for _ in 0..120 {
        a.run("text.insert", json!({"text": line})).unwrap();
        a.run("text.newParagraph", json!({})).unwrap();
    }
    let mut h = print_page(a);
    let before = h.state().session.export_layout_with(false).pages.len();
    h.state_mut().ui.print.preview = 2;
    h.run_steps(2);
    pick(&mut h, "Normal Margins", &narrow());
    let after = h.state().session.export_layout_with(false).pages.len();
    assert!(after < before, "{before} pages before, {after} after");
    assert_eq!(h.state().ui.print.preview, 0, "the preview starts again");
    let msg = format!("of {after} pages will print");
    assert!(h.query_by_label_contains(&msg).is_some(), "the count follows the new layout");
}
