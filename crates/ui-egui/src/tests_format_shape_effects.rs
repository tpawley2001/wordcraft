//! The Format Shape pane's Effects tab: Shadow, Reflection, Glow and Soft Edges sections with Word's fields, opened
//! at a section by `view.formatShapePane {"section": …}` (Shape Effects › … Options…).

use crate::WordApp;
use egui_kittest::kittest::Queryable;
use serde_json::json;

fn app_with_shape() -> WordApp {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
    a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    a
}

fn harness(a: WordApp) -> egui_kittest::Harness<'static, WordApp> {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        a,
    );
    h.run_steps(3);
    h
}

fn shown(h: &egui_kittest::Harness<'_, WordApp>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

#[test]
fn shadow_section_shows_words_fields() {
    let mut a = app_with_shape();
    a.run("shape.effects", json!({"shadow": "offsetBottomRight"})).unwrap();
    a.run("view.formatShapePane", json!({"value": true, "section": "shadow"})).unwrap();
    let h = harness(a);
    for label in ["Fill & Line", "Effects", "Shadow", "Reflection", "Glow", "Soft Edges", "Transparency", "Blur", "Angle", "Distance"] {
        assert!(shown(&h, label), "{label} missing");
    }
}

#[test]
fn glow_section_opens_alone() {
    let mut a = app_with_shape();
    a.run("view.formatShapePane", json!({"value": true, "section": "glow"})).unwrap();
    let h = harness(a);
    for label in ["Glow", "Size", "Transparency"] {
        assert!(shown(&h, label), "{label} missing");
    }
    assert!(!shown(&h, "Angle"), "the Shadow section stays closed");
}

#[test]
fn plain_open_keeps_the_fill_tab() {
    let mut a = app_with_shape();
    a.run("view.formatShapePane", json!({"value": true})).unwrap();
    let h = harness(a);
    assert!(shown(&h, "No fill") && shown(&h, "Solid fill"), "Fill & Line is the default tab");
    assert!(!shown(&h, "Distance"));
}
