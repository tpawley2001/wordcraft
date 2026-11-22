//! Shape Effects › Shadow lists Word's five Perspective shadows, checks the one the shape has and
//! applies one when clicked.

use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_doc::para::InlineObject;
use wordcraft_engine::Session;

#[test]
fn the_shadow_menu_lists_the_perspective_shadows() {
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(600.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let theme = app.session.doc.settings.theme_colors.clone();
            super::shape::shape_effects_menu(ui, app, &theme, None);
        },
        a,
    );
    h.run_steps(2);
    h.get_by_label("Shadow").hover();
    h.run();
    h.get_by_label("Shadow").click();
    h.run_steps(2);
    assert!(h.query_by_label("Perspective").is_some(), "a Perspective heading");
    for (_, label) in wordcraft_doc::effects::PERSPECTIVE_SHADOW_PRESETS {
        assert!(h.query_by_label(label).is_some(), "{label} in the menu");
    }
    h.get_by_label("Perspective: Upper Left").click();
    h.run_steps(2);
    let shadow = match wordcraft_engine::cmd::objects::selected(&h.state().session) {
        Some((_, InlineObject::Shape { effects, .. })) => effects.shadow,
        _ => None,
    };
    assert_eq!(shadow, wordcraft_doc::effects::Shadow::preset("perspectiveUpperLeft"));
}
