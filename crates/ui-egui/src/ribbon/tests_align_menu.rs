//! Layout › Arrange › Align (also Picture Format and Shape Format): Word's whole menu. Align Left,
//! Center, Right, Top, Middle, Bottom; Distribute Horizontally and Vertically; the Align to Page /
//! Align to Margin / Align Selected Objects choice the other items follow; Use Alignment Guides,
//! View Gridlines and Grid Settings….
use super::arrange::align_menu;
use super::*;
use egui_kittest::kittest::{By, Queryable};
use wordcraft_doc::para::Anchor;
use wordcraft_engine::Session;

fn item(label: &'static str) -> By<'static> {
    By::new().label_contains(label)
}

/// A 100 x 50 pt rectangle with Square wrapping, selected.
fn app_with_shape() -> crate::WordApp {
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("insert.shape", json!({"kind": "rectangle"})).unwrap();
    a.run("picture.size", json!({"width": 100, "height": 50})).unwrap();
    a.run("arrange.wrap", json!({"wrap": "square"})).unwrap();
    a
}

fn harness(a: crate::WordApp) -> egui_kittest::Harness<'static, crate::WordApp> {
    egui_kittest::Harness::builder().with_size(egui::vec2(320.0, 520.0)).build_ui_state(|ui, app: &mut crate::WordApp| align_menu(ui, app, None), a)
}

fn pick(h: &mut egui_kittest::Harness<'static, crate::WordApp>, label: &'static str) {
    h.get(item("Align")).click();
    h.run();
    h.get(item(label)).click();
    h.run();
}

/// (h_rel, x, v_rel, y) of the selected object.
fn place(a: &crate::WordApp) -> (Anchor, f32, Anchor, f32) {
    let (_, o) = wordcraft_engine::cmd::objects::selected(&a.session).unwrap();
    let f = o.frame().unwrap().2;
    (f.h_rel, f.x, f.v_rel, f.y)
}

#[test]
fn the_menu_has_every_item_word_has() {
    let mut h = harness(app_with_shape());
    h.run();
    h.get(item("Align")).click();
    h.run();
    for label in [
        "Align Left",
        "Align Center",
        "Align Right",
        "Align Top",
        "Align Middle",
        "Align Bottom",
        "Distribute Horizontally",
        "Distribute Vertically",
        "Align to Page",
        "Align to Margin",
        "Align Selected Objects",
        "Use Alignment Guides",
        "View Gridlines",
        "Grid Settings",
    ] {
        assert!(h.query(item(label)).is_some(), "the Align menu has {label}");
    }
}

#[test]
fn align_to_page_is_remembered_for_the_next_align() {
    let mut h = harness(app_with_shape());
    h.run();
    pick(&mut h, "Align Right");
    let (rel, margin_x, _, _) = place(h.state());
    assert_eq!(rel, Anchor::Margin, "one object aligns to the margin by default");
    pick(&mut h, "Align to Page");
    pick(&mut h, "Align Right");
    let (rel, page_x, _, _) = place(h.state());
    assert_eq!(rel, Anchor::Page, "after Align to Page, Align Right measures from the page");
    assert!(page_x > margin_x + 1.0, "the page's right edge is further out than the margin's: {page_x} > {margin_x}");
    // The choice stays for the next item too.
    pick(&mut h, "Align Bottom");
    assert_eq!(place(h.state()).2, Anchor::Page, "Align Bottom follows Align to Page as well");
    // And Align to Margin takes it back.
    pick(&mut h, "Align to Margin");
    pick(&mut h, "Align Top");
    let (_, _, v, y) = place(h.state());
    assert_eq!(v, Anchor::Margin);
    assert!(y.abs() < 0.01, "Align Top to the margin puts the top at the margin: y {y}");
}

#[test]
fn align_top_middle_bottom_from_the_menu() {
    let mut h = harness(app_with_shape());
    h.run();
    pick(&mut h, "Align Top");
    let top = place(h.state()).3;
    pick(&mut h, "Align Middle");
    let middle = place(h.state()).3;
    pick(&mut h, "Align Bottom");
    let bottom = place(h.state()).3;
    assert!(top < middle && middle < bottom, "{top} < {middle} < {bottom}");
}

#[test]
fn use_alignment_guides_toggles_the_option() {
    let mut h = harness(app_with_shape());
    h.run();
    let before = h.state().ui.alignment_guides;
    pick(&mut h, "Use Alignment Guides");
    assert_eq!(h.state().ui.alignment_guides, !before, "the item turns alignment guides off and on, as File › Options does");
}
