//! Home › Text Effects and Typography: Number Styles, Ligatures and Stylistic Sets list Word's
//! items in Word's order, check the selection's setting (nothing on a mixed selection), and each
//! row's props set that setting through `format.set`.
use super::typography::{contextual_alternates_item, ligature_items, number_style_items, stylistic_set_items};
use serde_json::{Value, json};
use wordcraft_engine::Session;

fn session() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::from_text("Figures 0123456789 office"));
    s.run("select.all", &json!({})).unwrap();
    s
}

fn state(s: &Session) -> Value {
    wordcraft_engine::cmd::format::state(s)
}

fn labels(rows: &[(String, Value, bool)]) -> Vec<String> {
    rows.iter().map(|r| r.0.clone()).collect()
}

fn checked(rows: &[(String, Value, bool)]) -> Vec<String> {
    rows.iter().filter(|r| r.2).map(|r| r.0.clone()).collect()
}

/// Runs the row labelled `label` and returns the new state.
fn pick(s: &mut Session, rows: &[(String, Value, bool)], label: &str) -> Value {
    let row = rows.iter().find(|r| r.0 == label).unwrap_or_else(|| panic!("no row {label}"));
    s.run("format.set", &json!({"props": row.1})).unwrap();
    state(s)
}

#[test]
fn number_styles_are_words_five_and_set_spacing_and_form() {
    let mut s = session();
    let rows = number_style_items(&state(&s));
    assert_eq!(labels(&rows), ["Default", "Proportional Lining", "Tabular Lining", "Proportional Old-style", "Tabular Old-style"]);
    assert_eq!(checked(&rows), ["Default"]);
    let st = pick(&mut s, &rows, "Tabular Old-style");
    assert_eq!((st["numSpacing"].as_str(), st["numForm"].as_str()), (Some("tabular"), Some("oldStyle")));
    assert_eq!(checked(&number_style_items(&st)), ["Tabular Old-style"]);
    let st = pick(&mut s, &number_style_items(&st), "Proportional Lining");
    assert_eq!((st["numSpacing"].as_str(), st["numForm"].as_str()), (Some("proportional"), Some("lining")));
    let st = pick(&mut s, &number_style_items(&st), "Default");
    assert_eq!((st["numSpacing"].as_str(), st["numForm"].as_str()), (Some("default"), Some("default")));
}

#[test]
fn ligatures_are_words_five_and_check_what_is_drawn() {
    let mut s = session();
    let rows = ligature_items(&state(&s));
    assert_eq!(labels(&rows), ["None", "Standard Only", "Standard and Contextual", "Historical and Discretionary", "All"]);
    // A run with no setting draws standard and contextual ligatures.
    assert_eq!(checked(&rows), ["Standard and Contextual"]);
    let st = pick(&mut s, &rows, "Historical and Discretionary");
    assert_eq!(st["ligatures"], "historicalDiscretional");
    assert_eq!(checked(&ligature_items(&st)), ["Historical and Discretionary"]);
    let st = pick(&mut s, &ligature_items(&st), "None");
    assert_eq!(st["ligatures"], "none");
    let st = pick(&mut s, &ligature_items(&st), "All");
    assert_eq!(st["ligatures"], "all");
}

#[test]
fn stylistic_sets_are_default_and_one_to_twenty() {
    let mut s = session();
    let rows = stylistic_set_items(&state(&s));
    let want: Vec<String> = std::iter::once("Default".to_string()).chain((1..=20).map(|n| format!("Stylistic Set {n}"))).collect();
    assert_eq!(labels(&rows), want);
    assert_eq!(checked(&rows), ["Default"]);
    let st = pick(&mut s, &rows, "Stylistic Set 3");
    assert_eq!(st["stylisticSet"], 3);
    assert_eq!(checked(&stylistic_set_items(&st)), ["Stylistic Set 3"]);
    let st = pick(&mut s, &stylistic_set_items(&st), "Default");
    assert_eq!(st["stylisticSet"], 0);
}

#[test]
fn use_contextual_alternates_toggles() {
    let mut s = session();
    let (label, props, on) = contextual_alternates_item(&state(&s));
    assert_eq!(label, "Use Contextual Alternates");
    assert!(on, "on by default");
    s.run("format.set", &json!({ "props": props })).unwrap();
    let (_, props, on) = contextual_alternates_item(&state(&s));
    assert!(!on);
    assert_eq!(state(&s)["contextualAlternates"], false);
    s.run("format.set", &json!({ "props": props })).unwrap();
    assert_eq!(state(&s)["contextualAlternates"], true);
}

#[test]
fn a_mixed_selection_checks_nothing() {
    let mut s = session();
    // Only the first word gets tabular old-style figures, set 2 and no ligatures.
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("select.word", &json!({})).unwrap();
    let props = json!({"numSpacing": "tabular", "numForm": "oldStyle", "stylisticSets": [{"id": 2, "on": true}], "ligatures": {"standard": false, "contextual": false, "historical": false, "discretional": false}, "contextualAlternates": false});
    s.run("format.set", &json!({ "props": props })).unwrap();
    s.run("select.all", &json!({})).unwrap();
    let st = state(&s);
    assert!(checked(&number_style_items(&st)).is_empty(), "{st}");
    assert!(checked(&ligature_items(&st)).is_empty(), "{st}");
    assert!(checked(&stylistic_set_items(&st)).is_empty(), "{st}");
    assert!(!contextual_alternates_item(&st).2, "{st}");
}
