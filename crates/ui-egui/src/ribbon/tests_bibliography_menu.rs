//! References › Bibliography is a menu (Bibliography, References, Works Cited, Insert
//! Bibliography) and Insert Citation offers Add New Placeholder…, as in Word.

use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_doc::{Document, Source};
use wordcraft_engine::Session;

fn harness() -> egui_kittest::Harness<'static, WordApp> {
    let mut d = Document::from_text("Text ");
    d.sources.push(Source { tag: "Smi20".into(), author: "Smith, John".into(), title: "A Book".into(), year: "2020".into(), ..Default::default() });
    let mut a = WordApp::new(Session::new(d), crate::Services::default());
    a.run("caret.docEnd", json!({})).unwrap();
    a.run("references.citation", json!({"tag": "Smi20"})).unwrap();
    a.run("text.newParagraph", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1800.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::references::references(app, ui), a);
    h.run_steps(2);
    h
}

fn heading_texts(a: &WordApp) -> Vec<String> {
    a.session.doc.body.iter().filter_map(|b| b.as_para()).filter(|p| p.props.style.as_deref() == Some("Heading1")).map(|p| p.plain_text()).collect()
}

#[test]
fn the_bibliography_menu_offers_words_entries() {
    let mut h = harness();
    h.get_by_label("Bibliography").click();
    h.run_steps(2);
    for name in ["References", "Works Cited", "Insert Bibliography"] {
        assert!(h.query_all_by_label_contains(name).next().is_some(), "{name} is in the menu");
    }
    h.get_by_label_contains("Works Cited").click();
    h.run_steps(2);
    assert_eq!(heading_texts(h.state()), vec!["Works Cited".to_string()]);
}

#[test]
fn add_new_placeholder_opens_the_placeholder_name_dialog() {
    let mut h = harness();
    h.get_by_label("Insert Citation").click();
    h.run_steps(2);
    h.get_by_label_contains("Add New Placeholder…").click();
    h.run_steps(2);
    assert_eq!(h.state().dialog.as_ref().map(crate::dialogs::Dialog::name), Some("placeholderName"));
}
