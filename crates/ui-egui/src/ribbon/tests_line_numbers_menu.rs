//! Layout › Line Numbers and Layout › Hyphenation list Word's items in Word's order and mark the
//! current choice; Suppress for Current Paragraph toggles `w:suppressLineNumbers` (ECMA-376 Part 1
//! §17.3.1.34) on the selected paragraphs.
use super::layout::{hyphenation_items, line_numbers_items};
use super::*;
use egui_kittest::kittest::{By, NodeT, Queryable};
use wordcraft_engine::Session;

type H = egui_kittest::Harness<'static, WordApp>;

fn app(text: &str) -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::from_text(text)), crate::Services::default())
}

fn harness(app: WordApp, items: fn(&mut Ui, &mut WordApp)) -> H {
    let mut h = egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(move |ui, app: &mut WordApp| items(ui, app), app);
    h.run_steps(2);
    h
}

/// Labels of the toggled-on items, check marks and spaces trimmed.
fn checked(h: &H) -> Vec<String> {
    h.query_all(By::new().predicate(|n| n.toggled() == Some(egui::accesskit::Toggled::True)))
        .filter_map(|n| n.accesskit_node().label())
        .map(|l| l.trim_start_matches('✓').trim().to_string())
        .collect()
}

/// The labels, top to bottom; panics when one is missing.
fn in_order(h: &H, labels: &[&str]) -> Vec<String> {
    let mut found: Vec<(f32, String)> = labels
        .iter()
        .map(|l| {
            let node = h
                .query_all(By::new().predicate(move |n| n.label().is_some_and(|x| x.trim_start_matches('✓').trim() == *l)))
                .next()
                .unwrap_or_else(|| panic!("menu has no `{l}`"));
            (node.rect().center().y, (*l).to_string())
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, l)| l).collect()
}

fn suppressed(app: &WordApp) -> bool {
    wordcraft_engine::cmd::para::selection_para(&app.session).suppress_line_numbers
}

const LINE_NUMBER_ITEMS: [&str; 6] =
    ["None", "Continuous", "Restart Each Page", "Restart Each Section", "Suppress for Current Paragraph", "Line Numbering Options…"];

#[test]
fn line_numbers_menu_lists_words_items_in_words_order() {
    let h = harness(app("Text"), line_numbers_items);
    assert_eq!(in_order(&h, &LINE_NUMBER_ITEMS), LINE_NUMBER_ITEMS);
}

#[test]
fn line_numbers_menu_checks_the_caret_sections_numbering() {
    let h = harness(app("Text"), line_numbers_items);
    assert_eq!(checked(&h), ["None"], "a new document numbers no lines");
    for (value, label) in [("restartPage", "Restart Each Page"), ("restartSection", "Restart Each Section"), ("continuous", "Continuous")] {
        let mut a = app("Text");
        a.run("layout.lineNumbers", serde_json::json!({"value": value})).unwrap();
        let h = harness(a, line_numbers_items);
        assert_eq!(checked(&h), [label], "{value}");
    }
}

#[test]
fn suppress_for_current_paragraph_toggles_every_selected_paragraph() {
    let mut a = app("one\ntwo\nthree");
    a.run("layout.lineNumbers", serde_json::json!({"value": "continuous"})).unwrap();
    a.run("select.all", serde_json::json!({})).unwrap();
    let mut h = harness(a, line_numbers_items);
    assert!(!checked(&h).contains(&"Suppress for Current Paragraph".to_string()));
    h.get_by_label("Suppress for Current Paragraph").click();
    h.run_steps(2);
    for at in ["caret.docStart", "caret.docEnd"] {
        h.state_mut().run(at, serde_json::json!({})).unwrap();
        assert!(suppressed(h.state()), "suppressed at {at}");
    }
    h.run_steps(2);
    assert_eq!(checked(&h), ["Continuous", "Suppress for Current Paragraph"], "the caret's paragraph is suppressed");
    // A second click takes it off the selected paragraphs again.
    h.state_mut().run("select.all", serde_json::json!({})).unwrap();
    h.run_steps(2);
    h.get_by_label("Suppress for Current Paragraph").click();
    h.run_steps(2);
    for at in ["caret.docStart", "caret.docEnd"] {
        h.state_mut().run(at, serde_json::json!({})).unwrap();
        assert!(!suppressed(h.state()), "not suppressed at {at}");
    }
}

#[test]
fn suppress_for_current_paragraph_is_one_undo_step() {
    let mut a = app("one\ntwo");
    a.run("select.all", serde_json::json!({})).unwrap();
    let mut h = harness(a, line_numbers_items);
    h.get_by_label("Suppress for Current Paragraph").click();
    h.run_steps(2);
    h.state_mut().run("edit.undo", serde_json::json!({})).unwrap();
    for at in ["caret.docStart", "caret.docEnd"] {
        h.state_mut().run(at, serde_json::json!({})).unwrap();
        assert!(!suppressed(h.state()), "undo cleared it at {at}");
    }
}

const HYPHENATION_ITEMS: [&str; 4] = ["None", "Automatic", "Manual…", "Hyphenation Options…"];

#[test]
fn hyphenation_menu_lists_none_first_and_checks_the_current_setting() {
    let h = harness(app("Text"), hyphenation_items);
    assert_eq!(in_order(&h, &HYPHENATION_ITEMS), HYPHENATION_ITEMS);
    assert_eq!(checked(&h), ["None"], "a new document doesn't hyphenate");
    let mut a = app("Text");
    a.run("layout.hyphenation", serde_json::json!({"value": true})).unwrap();
    let h = harness(a, hyphenation_items);
    assert_eq!(checked(&h), ["Automatic"]);
}
