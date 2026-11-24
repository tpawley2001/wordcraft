//! Shape Effects › Bevel and › 3-D Rotation: their own submenus (Bevel no longer inside Glow), Word's
//! 3-D Rotation gallery, and their 3-D Options… / 3-D Rotation Options… items.

use crate::WordApp;
use egui_kittest::kittest::{By, Queryable};
use serde_json::json;
use wordcraft_doc::effects::{BevelPreset, CameraPreset, ShapeEffects};
use wordcraft_doc::para::InlineObject;

fn app_with_shape() -> WordApp {
    let mut a = WordApp::new(wordcraft_engine::Session::new(wordcraft_doc::Document::new()), Default::default());
    a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    a
}

fn effects(a: &WordApp) -> ShapeEffects {
    match wordcraft_engine::cmd::objects::selected(&a.session) {
        Some((_, InlineObject::Shape { effects, .. })) => effects,
        o => panic!("{o:?}"),
    }
}

fn submenu(a: WordApp, section: &'static str) -> egui_kittest::Harness<'static, WordApp> {
    let mut m = egui_kittest::Harness::builder()
        .with_size(egui::vec2(900.0, 1400.0))
        .build_ui_state(move |ui, app: &mut WordApp| crate::ribbon::effect_submenu(ui, app, &[], None, section), a);
    m.run_steps(2);
    m
}

fn click(m: &mut egui_kittest::Harness<'_, WordApp>, label: &str) {
    m.get_all(By::new().label_contains(label)).next().unwrap_or_else(|| panic!("no item {label}")).click();
    m.run_steps(2);
}

fn has(m: &egui_kittest::Harness<'_, WordApp>, label: &str) -> bool {
    m.query_all(By::new().label_contains(label)).next().is_some()
}

#[test]
fn shape_effects_lists_bevel_and_3d_rotation_after_soft_edges() {
    assert_eq!(
        crate::ribbon::EFFECT_MENUS.to_vec(),
        vec![
            ("Shadow", "shadow"),
            ("Reflection", "reflection"),
            ("Glow", "glow"),
            ("Soft Edges", "softEdges"),
            ("Bevel", "threeDFormat"),
            ("3-D Rotation", "threeDRotation"),
        ]
    );
}

#[test]
fn glow_submenu_has_no_bevel_gallery() {
    let m = submenu(app_with_shape(), "glow");
    assert!(has(&m, "No Glow"));
    assert!(!has(&m, "Bevel"), "Bevel is its own Shape Effects submenu");
    assert!(!has(&m, "Circle"));
}

#[test]
fn bevel_submenu_applies_a_preset_and_ends_with_3d_options() {
    let mut m = submenu(app_with_shape(), "threeDFormat");
    assert!(has(&m, "No Bevel"));
    click(&mut m, "Circle");
    assert_eq!(effects(m.state()).bevel.map(|b| b.preset), Some(BevelPreset::Circle));

    let mut m = submenu(app_with_shape(), "threeDFormat");
    let options = m.get_all(By::new().label_contains("3-D Options…")).next().expect("3-D Options…").rect();
    let lowest = m.query_all(By::new().predicate(|n| n.bounding_box().is_some())).map(|n| n.rect().max.y).fold(0.0, f32::max);
    assert!(options.max.y >= lowest - 0.5, "3-D Options… is the last item");
    click(&mut m, "3-D Options…");
    assert!(m.state().session.view.format_shape_pane);
    assert_eq!(m.state().session.view.format_shape_section.as_deref(), Some("threeDFormat"));
}

#[test]
fn rotation_preset_replaces_custom_rotation_keeps_depth_and_undoes_in_one_step() {
    let mut a = app_with_shape();
    a.run("shape.effects", json!({"three_d": {"x": 40, "depth": {"size": 10}}})).unwrap();
    let before = effects(&a).three_d.expect("3-D settings");
    let mut m = submenu(a, "threeDRotation");
    for group in ["Parallel", "Perspective", "Oblique"] {
        assert!(has(&m, group), "group {group}");
    }
    let depth = m.state().session.undo_depth();
    click(&mut m, "Isometric: Left Down");
    let d = effects(m.state()).three_d.expect("3-D settings");
    assert_eq!(d.camera.preset, CameraPreset::IsometricLeftDown);
    assert_eq!(d.camera.rot, None, "a preset replaces the custom X rotation");
    assert_eq!(d.depth, 10.0, "depth is kept");
    assert_eq!(m.state().session.undo_depth(), depth + 1, "one undo step");
    m.state_mut().run("edit.undo", json!({})).unwrap();
    assert_eq!(effects(m.state()).three_d, Some(before));
}

#[test]
fn no_rotation_resets_the_camera() {
    let mut a = app_with_shape();
    a.run("shape.effects", json!({"three_d": {"preset": "obliqueTopLeft", "y": 20}})).unwrap();
    let mut m = submenu(a, "threeDRotation");
    click(&mut m, "No Rotation");
    let d = effects(m.state()).three_d.expect("3-D settings");
    assert_eq!(d.camera.preset, CameraPreset::OrthographicFront);
    assert_eq!(d.camera.rot, None);
}

#[test]
fn rotation_submenu_ends_with_its_options_item() {
    let mut m = submenu(app_with_shape(), "threeDRotation");
    let options = m.get_all(By::new().label_contains("3-D Rotation Options…")).next().expect("3-D Rotation Options…").rect();
    let lowest = m.query_all(By::new().predicate(|n| n.bounding_box().is_some())).map(|n| n.rect().max.y).fold(0.0, f32::max);
    assert!(options.max.y >= lowest - 0.5, "3-D Rotation Options… is the last item");
    click(&mut m, "3-D Rotation Options…");
    assert_eq!(m.state().session.view.format_shape_section.as_deref(), Some("threeDRotation"));
}
