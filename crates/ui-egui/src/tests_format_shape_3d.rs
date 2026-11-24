//! The Format Shape pane's 3-D Format and 3-D Rotation sections: each field runs
//! `shape.effects {"three_d": ..}`, a drag is one undo step, and Perspective is only editable for
//! a perspective camera.

use crate::WordApp;
use egui_kittest::kittest::{By, NodeT, Queryable};
use serde_json::json;
use wordcraft_doc::effects::ShapeEffects;
use wordcraft_doc::para::InlineObject;

fn app_with_shape(section: &str) -> WordApp {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
    a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    a.run("view.formatShapePane", json!({"value": true, "section": section})).unwrap();
    a
}

fn harness(a: WordApp) -> egui_kittest::Harness<'static, WordApp> {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 1400.0)).build_ui_state(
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

fn effects(a: &WordApp) -> ShapeEffects {
    match wordcraft_engine::cmd::objects::selected(&a.session) {
        Some((_, InlineObject::Shape { effects, .. })) => effects,
        o => panic!("{o:?}"),
    }
}

/// Drags the first number field named `label` to the right.
fn drag(h: &mut egui_kittest::Harness<'_, WordApp>, label: &str) {
    let field =
        h.query_all(By::new().role(egui::accesskit::Role::SpinButton).label(label)).next().unwrap_or_else(|| panic!("{label} field")).rect().center();
    h.hover_at(field);
    h.run_steps(1);
    h.drag_at(field);
    h.run_steps(1);
    for i in 1..=5 {
        h.hover_at(field + egui::vec2(8.0 * i as f32, 0.0));
        h.run_steps(1);
    }
    h.drop_at(field + egui::vec2(40.0, 0.0));
    h.run_steps(3);
}

#[test]
fn depth_size_drag_is_one_undo_step() {
    let mut h = harness(app_with_shape("threeDFormat"));
    for label in ["Top bevel", "Bottom bevel", "Depth", "Contour", "Material", "Lighting", "Reset"] {
        assert!(h.query_all_by_label(label).next().is_some(), "{label} missing");
    }
    let depth = h.state().session.undo_depth();
    drag(&mut h, "Size");
    let t = effects(h.state()).three_d.expect("3-D settings");
    assert!(t.depth > 0.0 && t.contour == 0.0, "{t:?}");
    assert_eq!(h.state().session.undo_depth(), depth + 1, "the drag is one undo step");
}

#[test]
fn x_rotation_drag_is_one_undo_step_and_perspective_follows_the_preset() {
    let mut a = app_with_shape("threeDRotation");
    a.run("shape.effects", json!({"three_d": {"depth": {"size": 10}}})).unwrap();
    let mut h = harness(a);
    let perspective = |h: &egui_kittest::Harness<'_, WordApp>| {
        h.query_all(By::new().role(egui::accesskit::Role::SpinButton).label("Perspective"))
            .next()
            .expect("Perspective field")
            .accesskit_node()
            .is_disabled()
    };
    assert!(perspective(&h), "a parallel camera has no perspective");
    let depth = h.state().session.undo_depth();
    drag(&mut h, "X Rotation");
    let t = effects(h.state()).three_d.expect("3-D settings");
    assert!(t.camera.rot.is_some_and(|r| r.lon > 0), "{t:?}");
    assert_eq!(t.depth, 10.0, "the depth stays");
    assert_eq!(h.state().session.undo_depth(), depth + 1, "the drag is one undo step");
    h.state_mut().run("shape.effects", json!({"three_d": {"preset": "perspectiveFront"}})).unwrap();
    h.run_steps(3);
    assert!(!perspective(&h), "a perspective camera takes Perspective");
}
