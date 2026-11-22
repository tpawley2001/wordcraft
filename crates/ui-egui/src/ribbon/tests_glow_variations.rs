//! Shape Effects › Glow and Text Effects › Glow: Word's Glow Variations grid, the theme's six
//! accents at 5, 8, 11 and 18 pt, each 60% transparent.

use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_doc::para::InlineObject;
use wordcraft_engine::Session;

fn open_glow(h: &mut egui_kittest::Harness<'static, WordApp>) {
    h.get_by_label("Glow").hover();
    h.run();
    h.get_by_label("Glow").click();
    h.run_steps(2);
}

#[test]
fn a_shape_glow_variation_applies_its_accent_size_and_transparency() {
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    let accent3 = a.session.doc.settings.theme_colors[6];
    let mut h = egui_kittest::Harness::builder().with_size(vec2(600.0, 700.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let theme = app.session.doc.settings.theme_colors.clone();
            super::shape::shape_effects_menu(ui, app, &theme, None);
        },
        a,
    );
    h.run_steps(2);
    open_glow(&mut h);
    assert!(h.query_by_label("Glow Variations").is_some());
    h.get_by_label("Glow: 11 point; Accent color 3").click();
    h.run_steps(2);
    let glow = match wordcraft_engine::cmd::objects::selected(&h.state().session) {
        Some((_, InlineObject::Shape { effects, .. })) => effects.glow,
        _ => None,
    };
    let g = glow.expect("the shape glows");
    assert_eq!(g.color, accent3, "accent 3's colour");
    assert_eq!(g.size, 11.0);
    assert_eq!(g.transparency, 60.0);
}

#[test]
fn the_text_glow_menu_has_a_cell_per_size_and_accent() {
    let a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Glowing")), crate::Services::default());
    let mut h = egui_kittest::Harness::builder().with_size(vec2(600.0, 700.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let theme = app.session.doc.settings.theme_colors.clone();
            crate::wordart_menus::effects_menu(ui, app, &theme, false);
        },
        a,
    );
    h.run_steps(2);
    open_glow(&mut h);
    let cells = h.query_all_by_label_contains("point; Accent color").count();
    assert_eq!(cells, 24, "4 sizes × 6 accents");
}
