//! Layout › Arrange › Align: which of its items are off for how many selected objects. Align
//! Selected Objects needs two; Distribute relative to the selected objects needs three.
use super::arrange::align_menu;
use super::*;
use egui_kittest::kittest::{By, NodeT, Queryable};
use wordcraft_engine::Session;

/// `n` floating squares, each a paragraph apart, all selected.
fn app_with_squares(n: usize) -> crate::WordApp {
    let mut a = crate::WordApp::new(Session::new(wordcraft_doc::Document::new()), crate::Services::default());
    a.run("document.setText", json!({"text": "one\ntwo\nthree\nfour"})).unwrap();
    a.run("select.all", json!({})).unwrap();
    a.run("select.collapse", json!({})).unwrap();
    for i in 0..n {
        if i > 0 {
            a.run("select.collapse", json!({"end": true})).unwrap();
        }
        a.run("insert.shape", json!({"kind": "rectangle", "width": 20, "height": 20})).unwrap();
        a.run("arrange.bounds", json!({"page": 0, "x": 100 + 60 * i, "y": 100 + 40 * i})).unwrap();
    }
    for i in 0..n {
        a.run("select.addObject", json!({"index": i})).unwrap();
    }
    assert_eq!(wordcraft_engine::cmd::objects::picked_objects(&a.session).len(), n);
    a
}

fn open(a: crate::WordApp) -> egui_kittest::Harness<'static, crate::WordApp> {
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(320.0, 520.0))
        .build_ui_state(|ui, app: &mut crate::WordApp| align_menu(ui, app, None), a);
    h.run();
    h.get(By::new().label_contains("Align")).click();
    h.run();
    h
}

fn off(h: &egui_kittest::Harness<'static, crate::WordApp>, label: &'static str) -> bool {
    h.get(By::new().label_contains(label)).accesskit_node().is_disabled()
}

#[test]
fn align_selected_objects_needs_two_objects() {
    let h = open(app_with_squares(1));
    assert!(off(&h, "Align Selected Objects"), "one object has nothing to line up with");
    assert!(!off(&h, "Align to Page") && !off(&h, "Align to Margin"));
    let h = open(app_with_squares(2));
    assert!(!off(&h, "Align Selected Objects"), "two objects can line up with each other");
}

#[test]
fn distribute_relative_to_the_selection_needs_three_objects() {
    // Two objects: the default is Align Selected Objects, which can't space two apart.
    let mut h = open(app_with_squares(2));
    assert!(off(&h, "Distribute Horizontally") && off(&h, "Distribute Vertically"));
    // Relative to the page, two objects (or one) are spread across it.
    h.get(By::new().label_contains("Align to Page")).click();
    h.run();
    h.get(By::new().label_contains("Align")).click();
    h.run();
    assert!(!off(&h, "Distribute Horizontally") && !off(&h, "Distribute Vertically"));
    let h = open(app_with_squares(3));
    assert!(!off(&h, "Distribute Horizontally"), "three objects distribute between the outer two");
    let h = open(app_with_squares(1));
    assert!(!off(&h, "Distribute Vertically"), "one object distributes relative to the margin");
}

#[test]
fn align_selected_objects_with_one_object_falls_back_to_the_margin() {
    let mut a = app_with_squares(1);
    a.run("ui.alignTo", json!({"value": "selected"})).unwrap();
    let mut h = open(a);
    h.get(By::new().label_contains("Align Right")).click();
    h.run();
    let (_, o) = wordcraft_engine::cmd::objects::selected(&h.state().session).unwrap();
    assert_eq!(o.frame().unwrap().2.h_rel, wordcraft_doc::para::Anchor::Margin, "it aligns to the margin instead of failing");
}
