//! Mailings › Start Mail Merge › Envelopes… and Labels… start that kind of merge and open its
//! options dialog, as Word does.
use super::mailings::start_mail_merge_items;
use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_engine::Session;

type H = egui_kittest::Harness<'static, WordApp>;

fn click(item: &str) -> H {
    let app = WordApp::new(Session::new(wordcraft_doc::Document::from_text("Dear")), crate::Services::default());
    let mut h =
        egui_kittest::Harness::builder().with_size(vec2(400.0, 600.0)).build_ui_state(|ui, app: &mut WordApp| start_mail_merge_items(ui, app), app);
    h.run_steps(2);
    h.get_by(|n| n.label().is_some_and(|x| x.trim_start_matches('✓').trim() == item)).click();
    h.run_steps(2);
    h
}

#[test]
fn labels_item_starts_a_labels_merge_and_opens_the_labels_dialog() {
    let h = click("Labels…");
    let app = h.state();
    assert_eq!(app.session.merge.kind, "labels");
    assert_eq!(app.dialog.as_ref().map(|d| d.name()), Some("labels"), "the Labels dialog is open");
}

#[test]
fn envelopes_item_starts_an_envelopes_merge_and_opens_the_envelopes_dialog() {
    let h = click("Envelopes…");
    let app = h.state();
    assert_eq!(app.session.merge.kind, "envelopes");
    assert_eq!(app.dialog.as_ref().map(|d| d.name()), Some("envelopes"), "the Envelopes dialog is open");
}

#[test]
fn letters_item_opens_no_dialog() {
    let h = click("Letters");
    let app = h.state();
    assert_eq!(app.session.merge.kind, "letters");
    assert!(app.dialog.is_none());
}
