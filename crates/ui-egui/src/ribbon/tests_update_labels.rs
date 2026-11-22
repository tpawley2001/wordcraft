//! Mailings › Update Labels is on only for a labels merge, as in Word (#4880).

use super::*;
use egui_kittest::kittest::{NodeT, Queryable};
use wordcraft_doc::Document;
use wordcraft_engine::Session;

fn update_labels_disabled(kind: &str) -> bool {
    let mut a = WordApp::new(Session::new(Document::from_text("Text")), crate::Services::default());
    a.run("mailings.start", json!({"kind": kind})).unwrap();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1800.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::mailings::mailings(app, ui), a);
    h.run_steps(2);
    h.get_by_label("Update Labels").accesskit_node().is_disabled()
}

#[test]
fn update_labels_is_on_only_for_a_labels_merge() {
    assert!(update_labels_disabled("letters"), "off for letters");
    assert!(!update_labels_disabled("labels"), "on for labels");
}
