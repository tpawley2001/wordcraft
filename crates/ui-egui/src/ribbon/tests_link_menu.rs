//! Insert › Link is a split button, as in Word: the main half opens Insert Hyperlink, the arrow
//! lists Recent Items (the recent documents) and Insert Link….

use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_doc::Document;
use wordcraft_engine::Session;

fn harness(recent: &[&str]) -> egui_kittest::Harness<'static, WordApp> {
    let mut a = WordApp::new(Session::new(Document::from_text("See ")), crate::Services::default());
    a.run("caret.docEnd", json!({})).unwrap();
    a.ui.recent = recent.iter().map(|s| s.to_string()).collect();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(2400.0, 400.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::insert::insert(app, ui), a);
    h.run_steps(2);
    h
}

/// The nodes named exactly "Link": the arrow is the right-most (or lowest) one.
fn halves(h: &egui_kittest::Harness<'static, WordApp>) -> (egui::Rect, egui::Rect) {
    let rects: Vec<egui::Rect> = h.query_all_by_label("Link").map(|n| n.rect()).collect();
    assert!(rects.len() >= 2, "Link is a split button: {rects:?}");
    let key = |r: &egui::Rect| r.max.x + r.max.y;
    let arrow = *rects.iter().max_by(|a, b| key(a).total_cmp(&key(b))).unwrap();
    let main = *rects.iter().min_by(|a, b| key(a).total_cmp(&key(b))).unwrap();
    (main, arrow)
}

fn click_at(h: &mut egui_kittest::Harness<'static, WordApp>, r: egui::Rect) {
    let node = h.query_all_by_label("Link").find(|n| n.rect() == r).unwrap();
    node.click();
    h.run_steps(2);
}

fn open_arrow(h: &mut egui_kittest::Harness<'static, WordApp>) {
    let (_, arrow) = halves(h);
    click_at(h, arrow);
}

/// Every (target, text) linked run in the body, in order.
fn links(a: &WordApp) -> Vec<(String, String)> {
    a.session
        .doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| p.run_ranges().filter_map(|(r, c)| Some((c.link.clone()?, p.text.get(r)?.to_string()))).collect::<Vec<_>>())
        .collect()
}

#[test]
fn link_menu_lists_recent_documents_then_insert_link() {
    let mut h = harness(&["/tmp/alpha.docx", "/tmp/beta.docx"]);
    open_arrow(&mut h);
    let y = |name: &str| h.query_all_by_label(name).map(|n| n.rect().min.y).fold(f32::NAN, f32::max);
    let (alpha, beta, more) = (y("alpha.docx"), y("beta.docx"), y("Insert Link…"));
    assert!(alpha.is_finite() && beta.is_finite() && more.is_finite(), "recent items and Insert Link…");
    assert!(alpha < beta && beta < more, "most recent first, Insert Link… last");
    assert!(h.query_all_by_label_contains("Recent Items").next().is_some());
}

#[test]
fn link_menu_recent_item_inserts_a_link_named_after_the_file() {
    let mut h = harness(&["/tmp/alpha.docx", "/tmp/beta.docx"]);
    open_arrow(&mut h);
    h.get_by_label("beta.docx").click();
    h.run_steps(2);
    assert_eq!(links(h.state()), vec![("/tmp/beta.docx".to_string(), "beta.docx".to_string())]);
    assert!(h.state().dialog.is_none(), "a recent item inserts directly");
}

#[test]
fn link_main_half_still_opens_the_dialog() {
    let mut h = harness(&["/tmp/alpha.docx"]);
    let (main, _) = halves(&h);
    click_at(&mut h, main);
    assert!(matches!(h.state().dialog, Some(crate::dialogs::Dialog::Link { .. })), "{:?}", h.state().dialog.is_some());
}

#[test]
fn link_menu_without_recent_documents_says_so() {
    let mut h = harness(&[]);
    open_arrow(&mut h);
    assert!(h.query_all_by_label_contains("No recent items").next().is_some());
    assert!(h.query_all_by_label("Insert Link…").next().is_some());
}
