//! Shape Effects › … Options… (the last item of each submenu) and the Format Shape pane's Effects
//! fields: a drag is one undo step, and showing an inner shadow's fields doesn't add an outer one.

use crate::WordApp;
use egui_kittest::kittest::{By, Queryable};
use serde_json::json;
use wordcraft_doc::effects::ShapeEffects;
use wordcraft_doc::para::InlineObject;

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

fn effects(a: &WordApp) -> ShapeEffects {
    match wordcraft_engine::cmd::objects::selected(&a.session) {
        Some((_, InlineObject::Shape { effects, .. })) => effects,
        o => panic!("{o:?}"),
    }
}

/// Each submenu ends with its Options… item, below every other item; it opens the pane at its
/// section.
#[test]
fn each_options_item_ends_its_submenu_and_opens_its_section() {
    for (item, section) in
        [("Shadow Options…", "shadow"), ("Reflection Options…", "reflection"), ("Glow Options…", "glow"), ("Soft Edges Options…", "softEdges")]
    {
        let mut m = egui_kittest::Harness::builder()
            .with_size(egui::vec2(900.0, 1400.0))
            .build_ui_state(move |ui, app: &mut WordApp| crate::ribbon::effect_submenu(ui, app, &[], None, section), app_with_shape());
        m.run_steps(2);
        // Menu items' names end with their (empty) shortcut column.
        let options = m.get_all(By::new().label_contains(item)).next().expect(item).rect();
        let lowest = m.query_all(By::new().predicate(|n| n.bounding_box().is_some())).map(|n| n.rect().max.y).fold(0.0, f32::max);
        assert!(options.max.y >= lowest - 0.5, "{item} is the last item");
        m.get_all(By::new().label_contains(item)).next().expect(item).click();
        m.run_steps(2);
        let a = m.state_mut();
        assert!(a.session.view.format_shape_pane, "{item} opens the pane");
        assert_eq!(a.session.view.format_shape_section.as_deref(), Some(section));
    }
}

/// Dragging Distance changes the shadow and undoes as one step.
#[test]
fn dragging_distance_is_one_undo_step() {
    let mut a = app_with_shape();
    a.run("shape.effects", json!({"shadow": "offsetBottomRight"})).unwrap();
    a.run("view.formatShapePane", json!({"value": true, "section": "shadow"})).unwrap();
    let before = effects(&a).shadow.expect("a shadow");
    let mut h = harness(a);
    let depth = h.state().session.undo_depth();
    let field = h.query_all(By::new().role(egui::accesskit::Role::SpinButton).label("Distance")).next().expect("the Distance field").rect().center();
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
    let after = effects(h.state()).shadow.expect("still a shadow");
    assert!(after.distance > before.distance, "{before:?} → {after:?}");
    assert_eq!(h.state().session.undo_depth(), depth + 1, "the drag is one undo step");
}

/// Showing a shape's inner shadow in the Shadow section changes nothing: no outer shadow.
#[test]
fn opening_the_pane_on_an_inner_shadow_adds_no_outer_shadow() {
    let mut a = app_with_shape();
    a.run("shape.effects", json!({"innerShadow": "insideTop"})).unwrap();
    a.run("view.formatShapePane", json!({"value": true, "section": "shadow"})).unwrap();
    let (doc, depth) = (a.session.doc.clone(), a.session.undo_depth());
    let mut h = harness(a);
    h.run_steps(3);
    assert!(h.query_all_by_label("Distance").next().is_some(), "the Shadow section is open");
    let e = effects(h.state());
    assert!(e.shadow.is_none() && e.inner_shadow.is_some(), "{e:?}");
    assert!(h.state().session.doc == doc);
    assert_eq!(h.state().session.undo_depth(), depth);
}
