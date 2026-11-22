//! Shape Format › Shape Effects › Shadow: the Inner group lists Word's nine inside shadows, the
//! current one checked; choosing one replaces the shape's outer shadow.
use super::shape::shadow_items;
use super::*;
use egui_kittest::kittest::{By, NodeT, Queryable};
use wordcraft_doc::effects::{INNER_SHADOW_PRESETS, InnerShadow, ShapeEffects};
use wordcraft_engine::Session;

type H = egui_kittest::Harness<'static, WordApp>;

fn app_with_shape() -> WordApp {
    let mut a = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Text")), crate::Services::default());
    a.run("insert.shape", serde_json::json!({"kind": "rectangle"})).unwrap();
    a.run("shape.effects", serde_json::json!({"shadow": "offsetBottomRight"})).unwrap();
    a
}

fn harness(app: WordApp) -> H {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 900.0)).build_ui_state(shadow_items, app);
    h.run_steps(2);
    h
}

fn effects(app: &WordApp) -> ShapeEffects {
    match wordcraft_engine::cmd::objects::selected(&app.session) {
        Some((_, wordcraft_doc::para::InlineObject::Shape { effects, .. })) => effects,
        o => panic!("no shape selected: {o:?}"),
    }
}

fn checked(h: &H) -> Vec<String> {
    h.query_all(By::new().predicate(|n| n.toggled() == Some(egui::accesskit::Toggled::True)))
        .filter_map(|n| n.accesskit_node().label())
        .map(|l| l.trim_start_matches('✓').trim().to_string())
        .collect()
}

#[test]
fn inside_bottom_replaces_the_outer_shadow_and_is_checked() {
    let mut h = harness(app_with_shape());
    for (_, label) in INNER_SHADOW_PRESETS {
        assert!(h.query_by_label(label).is_some(), "menu has `{label}`");
    }
    assert!(checked(&h).is_empty(), "no inner shadow yet");
    h.get_by_label("Inside: Bottom").click();
    h.run_steps(2);
    let fx = effects(h.state());
    assert_eq!(fx.inner_shadow, InnerShadow::preset("insideBottom"));
    assert!(fx.shadow.is_none(), "the outer shadow is gone: {fx:?}");
    let h = harness(std::mem::replace(h.state_mut(), app_with_shape()));
    assert_eq!(checked(&h), ["Inside: Bottom"]);
}
