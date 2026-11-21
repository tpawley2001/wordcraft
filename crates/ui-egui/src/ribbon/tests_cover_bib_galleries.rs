//! Insert › Cover Page and References › Bibliography list the document's own Cover Pages and
//! Bibliographies gallery entries and end with Save Selection to Cover Page / Bibliography
//! Gallery…, which opens Create New Building Block on that gallery, as in Word.

use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_doc::{BuildingBlock, Document, StoryRef};
use wordcraft_engine::Session;

fn entry(name: &str, gallery: &str, text: &str) -> BuildingBlock {
    let src = Document::from_text(text);
    BuildingBlock { name: name.into(), gallery: gallery.into(), category: "General".into(), blocks: src.body.to_vec(), ..Default::default() }
}

fn app(select: bool) -> WordApp {
    let mut d = Document::from_text("Alpha beta");
    d.glossary = vec![entry("My Cover", "coverPg", "Our cover"), entry("My Sources", "bib", "Our sources")];
    let mut a = WordApp::new(Session::new(d), crate::Services::default());
    if select {
        a.run("select.all", json!({})).unwrap();
    } else {
        a.run("caret.docEnd", json!({})).unwrap();
    }
    a
}

fn insert_tab(select: bool) -> egui_kittest::Harness<'static, WordApp> {
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1800.0, 400.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::insert::insert(app, ui), app(select));
    h.run_steps(2);
    h
}

fn references_tab(select: bool) -> egui_kittest::Harness<'static, WordApp> {
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1800.0, 400.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::references::references(app, ui), app(select));
    h.run_steps(2);
    h
}

fn gallery_opened(a: &WordApp) -> Option<String> {
    match &a.dialog {
        Some(crate::dialogs::Dialog::NewBuildingBlock { form }) => Some(form.gallery.clone()),
        _ => None,
    }
}

#[test]
fn the_cover_page_menu_lists_the_documents_cover_and_inserts_it_first() {
    let mut h = insert_tab(false);
    h.get_by_label("Cover Page").click();
    h.run_steps(2);
    assert!(h.query_all_by_label_contains("Save Selection to Cover Page Gallery…").next().is_some());
    assert!(h.query_all_by_label_contains("My Sources").next().is_none(), "a Bibliographies entry isn't a cover");
    h.get_by_label_contains("My Cover").click();
    h.run_steps(2);
    let text = h.state().session.doc.plain_text(StoryRef::Body);
    assert!(text.starts_with("Our cover") && text.contains("Alpha beta"), "{text:?}");
}

#[test]
fn save_selection_to_cover_page_gallery_opens_on_cover_pages() {
    let mut h = insert_tab(true);
    h.get_by_label("Cover Page").click();
    h.run_steps(2);
    h.get_by_label_contains("Save Selection to Cover Page Gallery…").click();
    h.run_steps(2);
    assert_eq!(gallery_opened(h.state()).as_deref(), Some("coverPg"));
}

#[test]
fn the_bibliography_menu_lists_the_documents_bibliography_and_inserts_it() {
    let mut h = references_tab(false);
    h.get_by_label("Bibliography").click();
    h.run_steps(2);
    assert!(h.query_all_by_label_contains("Save Selection to Bibliography Gallery…").next().is_some());
    assert!(h.query_all_by_label_contains("My Cover").next().is_none(), "a Cover Pages entry isn't a bibliography");
    h.get_by_label_contains("My Sources").click();
    h.run_steps(2);
    let text = h.state().session.doc.plain_text(StoryRef::Body);
    assert!(text.contains("Alpha beta") && text.contains("Our sources"), "{text:?}");
}

#[test]
fn save_selection_to_bibliography_gallery_opens_on_bibliographies() {
    let mut h = references_tab(true);
    h.get_by_label("Bibliography").click();
    h.run_steps(2);
    h.get_by_label_contains("Save Selection to Bibliography Gallery…").click();
    h.run_steps(2);
    assert_eq!(gallery_opened(h.state()).as_deref(), Some("bib"));
}
