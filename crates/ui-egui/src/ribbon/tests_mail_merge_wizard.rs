//! Mailings › Start Mail Merge lists Word's items in Word's order, ending with Step-by-Step Mail
//! Merge Wizard…, which opens the Mail Merge task pane at step 1 of 6; `ui.mailMergeWizard` moves
//! between the steps and closes it.
use super::mailings::start_mail_merge_items;
use super::*;
use egui_kittest::kittest::{By, Queryable};
use serde_json::json;
use wordcraft_engine::Session;

type H = egui_kittest::Harness<'static, WordApp>;

fn app() -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::from_text("Dear")), crate::Services::default())
}

fn harness(app: WordApp) -> H {
    let mut h =
        egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(|ui, app: &mut WordApp| start_mail_merge_items(ui, app), app);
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

const ITEMS: [&str; 7] =
    ["Letters", "E-mail Messages", "Envelopes…", "Labels…", "Directory", "Normal Word Document", "Step-by-Step Mail Merge Wizard…"];

#[test]
fn start_mail_merge_lists_words_items_in_words_order() {
    let h = harness(app());
    assert_eq!(in_order(&h, &ITEMS), ITEMS);
}

#[test]
fn the_wizard_item_opens_the_pane_at_step_one() {
    let mut h = harness(app());
    assert_eq!(h.state().mail_merge_wizard_step(), None);
    h.get_by(|n| n.label().is_some_and(|x| clean(&x) == "Step-by-Step Mail Merge Wizard…")).click();
    h.run_steps(2);
    assert_eq!(h.state().mail_merge_wizard_step(), Some(1));
}

#[test]
fn labels_item_still_starts_a_labels_merge() {
    let mut h = harness(app());
    h.get_by(|n| n.label().is_some_and(|x| clean(&x) == "Labels…")).click();
    h.run_steps(2);
    assert_eq!(h.state().session.merge.kind, "labels");
}

#[test]
fn the_command_goes_to_a_step_and_closes() {
    let mut a = app();
    assert_eq!(a.run("ui.mailMergeWizard", json!({})).unwrap()["step"], 1);
    assert_eq!(a.run("ui.mailMergeWizard", json!({"step": 3})).unwrap()["step"], 3);
    assert_eq!(a.mail_merge_wizard_step(), Some(3));
    assert!(a.run("ui.mailMergeWizard", json!({"step": 7})).is_err());
    assert!(a.run("ui.mailMergeWizard", json!({"step": 0})).is_err());
    assert_eq!(a.mail_merge_wizard_step(), Some(3), "a bad step leaves it where it was");
    assert!(a.run("ui.mailMergeWizard", json!({"close": true})).unwrap()["step"].is_null());
    assert_eq!(a.mail_merge_wizard_step(), None);
}

#[test]
fn reopening_goes_back_to_the_step_it_was_on() {
    let mut a = app();
    a.run("ui.mailMergeWizard", json!({"step": 4})).unwrap();
    a.run("ui.mailMergeWizard", json!({"close": true})).unwrap();
    assert_eq!(a.run("ui.mailMergeWizard", json!({})).unwrap()["step"], 4);
}
