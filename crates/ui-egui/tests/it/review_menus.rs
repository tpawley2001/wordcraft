//! Review › Display for Review lists Word's four modes and switches to the one clicked; the
//! Accept and Reject menus have their All Changes Shown items.

use serde_json::json;
use wordcraft_engine::{Markup, Session};
use wordcraft_ui_egui::{Services, WordApp};

type H = egui_kittest::Harness<'static, WordApp>;

/// A WordCraft window on the Review tab with a tracked insertion.
fn review_tab() -> H {
    let mut app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("one two")), Services::default());
    app.ui.language = "en".into();
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 900.0)).build_ui_state(
        |ui, app: &mut WordApp| {
            let ctx = ui.ctx().clone();
            app.logic(&ctx);
            app.ui(ui);
        },
        app,
    );
    for _ in 0..6 {
        h.step();
    }
    let s = h.state_mut();
    s.run("review.trackChanges", json!({"value": true})).unwrap();
    s.run("caret.docEnd", json!({})).unwrap();
    s.run("text.insert", json!({"text": " NEW"})).unwrap();
    s.run("ui.tab", json!({"tab": "Review"})).unwrap();
    for _ in 0..3 {
        h.step();
    }
    h
}

fn steps(h: &mut H) {
    for _ in 0..3 {
        h.step();
    }
}

/// The labels of the enabled (or all) buttons on screen.
fn buttons(h: &H, enabled_only: bool) -> Vec<String> {
    use egui_kittest::kittest::{NodeT, Queryable};
    h.query_all(egui_kittest::kittest::By::new().role(egui::accesskit::Role::Button))
        .filter(|n| !enabled_only || !n.accesskit_node().is_disabled())
        .filter_map(|n| n.accesskit_node().label().map(|l| l.trim().to_string()))
        .collect()
}

/// Click the button labelled `label` (its first one).
fn click(h: &mut H, label: &str) {
    use egui_kittest::kittest::{NodeT, Queryable};
    h.query_all(egui_kittest::kittest::By::new().role(egui::accesskit::Role::Button))
        .find(|n| n.accesskit_node().label().as_deref().map(str::trim) == Some(label))
        .unwrap_or_else(|| panic!("a {label} button is on screen"))
        .click();
    steps(h);
}

/// Open the Display for Review list (its box shows the current mode's name).
fn open_display(h: &mut H) {
    use egui_kittest::kittest::{NodeT, Queryable};
    h.query_all(egui_kittest::kittest::By::new().role(egui::accesskit::Role::Button))
        .find(|n| n.accesskit_node().label().is_some_and(|l| l.contains("Display for Review")))
        .expect("the Display for Review list is on the ribbon")
        .click();
    steps(h);
}

#[test]
fn display_for_review_lists_four_modes_in_word_order() {
    let mut h = review_tab();
    open_display(&mut h);
    let labels = buttons(&h, false);
    let at = |name: &str| labels.iter().position(|l| l == name).unwrap_or_else(|| panic!("{name} is in the list: {labels:?}"));
    assert!(at("Simple Markup") < at("All Markup") && at("All Markup") < at("No Markup") && at("No Markup") < at("Original"));
    click(&mut h, "Original");
    assert_eq!(h.state().session.view.markup_mode(), Markup::Original);
    open_display(&mut h);
    click(&mut h, "Simple Markup");
    assert_eq!(h.state().session.view.markup_mode(), Markup::Simple);
}

#[test]
fn accept_and_reject_menus_offer_all_changes_shown() {
    let mut h = review_tab();
    for (menu, shown, all) in
        [("Accept", "Accept All Changes Shown", "Accept All Changes"), ("Reject", "Reject All Changes Shown", "Reject All Changes")]
    {
        click(&mut h, menu);
        let labels = buttons(&h, false);
        let at = |name: &str| labels.iter().position(|l| l == name).unwrap_or_else(|| panic!("{name} is in the {menu} menu: {labels:?}"));
        assert!(at(shown) < at(all), "{shown} comes before {all}");
        assert!(!buttons(&h, true).iter().any(|l| l == shown), "{shown} is greyed while every kind is shown");
        h.key_press(egui::Key::Escape);
        steps(&mut h);
    }
    // With formatting hidden, Accept All Changes Shown is there to click, and resolves the insertion.
    h.state_mut().run("review.trackingOptions", json!({"formatting": false})).unwrap();
    steps(&mut h);
    click(&mut h, "Accept");
    click(&mut h, "Accept All Changes Shown");
    let s = &mut h.state_mut().session;
    assert_eq!(s.run("review.changes", &json!({})).unwrap().as_array().map_or(0, Vec::len), 0);
}
