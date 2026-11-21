//! Home › Editing › Select lists Word's items in Word's order (Select All, Select Objects, Select All
//! Text With Similar Formatting, Selection Pane…), with WordCraft's Select Paragraph and Select
//! Sentence after them; Select Objects is a mode with a check mark.
use super::home::select_items;
use super::*;
use egui_kittest::kittest::{By, NodeT, Queryable};
use wordcraft_engine::Session;

type H = egui_kittest::Harness<'static, WordApp>;

fn app(text: &str) -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::from_text(text)), crate::Services::default())
}

fn harness(app: WordApp) -> H {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(|ui, app: &mut WordApp| select_items(ui, app), app);
    h.run_steps(2);
    h
}

fn clean(l: &str) -> String {
    l.trim_start_matches('✓').trim().to_string()
}

/// The labels, top to bottom; panics when one is missing.
fn in_order(h: &H, labels: &[&str]) -> Vec<String> {
    let mut found: Vec<(f32, String)> = labels
        .iter()
        .map(|l| {
            let node = h
                .query_all(By::new().predicate(move |n| n.label().is_some_and(|x| clean(&x) == *l)))
                .next()
                .unwrap_or_else(|| panic!("menu has no `{l}`"));
            (node.rect().center().y, (*l).to_string())
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, l)| l).collect()
}

/// Labels of the toggled-on items.
fn checked(h: &H) -> Vec<String> {
    h.query_all(By::new().predicate(|n| n.toggled() == Some(egui::accesskit::Toggled::True)))
        .filter_map(|n| n.accesskit_node().label())
        .map(|l| clean(&l))
        .collect()
}

const ITEMS: [&str; 6] =
    ["Select All", "Select Objects", "Select All Text With Similar Formatting", "Selection Pane…", "Select Paragraph", "Select Sentence"];

#[test]
fn select_menu_lists_words_items_in_words_order_then_paragraph_and_sentence() {
    let h = harness(app("Text"));
    assert_eq!(in_order(&h, &ITEMS), ITEMS);
}

#[test]
fn select_objects_is_off_and_unchecked_at_start() {
    let h = harness(app("Text"));
    assert!(!h.state().select_objects_mode());
    assert!(!checked(&h).iter().any(|l| l == "Select Objects"), "{:?}", checked(&h));
}

#[test]
fn select_objects_click_turns_the_mode_on_with_a_check_and_again_turns_it_off() {
    let mut h = harness(app("Text"));
    h.get_by(|n| n.label().is_some_and(|x| clean(&x) == "Select Objects")).click();
    h.run_steps(2);
    assert!(h.state().select_objects_mode());
    assert!(checked(&h).iter().any(|l| l == "Select Objects"), "{:?}", checked(&h));
    h.get_by(|n| n.label().is_some_and(|x| clean(&x) == "Select Objects")).click();
    h.run_steps(2);
    assert!(!h.state().select_objects_mode());
}

#[test]
fn set_select_objects_mode_shows_the_check_mark() {
    let mut a = app("Text");
    a.set_select_objects_mode(true);
    let h = harness(a);
    assert!(checked(&h).iter().any(|l| l == "Select Objects"), "{:?}", checked(&h));
}
