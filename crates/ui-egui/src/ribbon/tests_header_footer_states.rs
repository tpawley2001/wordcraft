//! The Header & Footer tab's states: selected on entering a header and back to the tab that was
//! showing on leaving, Link to Previous greyed out in the first section, and Different First Page
//! clicked in a later section's header changing that section only.

use super::*;
use egui_kittest::kittest::{NodeT, Queryable};
use wordcraft_doc::Document;
use wordcraft_engine::Session;

/// "One" in section 1, "Two" in section 2, one page each.
fn two_sections() -> WordApp {
    let mut s = Session::new(Document::from_text("One\nTwo"));
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("caret.end", &json!({})).unwrap();
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    assert_eq!(s.doc.sections().len(), 2);
    WordApp::new(s, crate::Services::default())
}

fn tab_harness(a: WordApp) -> egui_kittest::Harness<'static, WordApp> {
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(2400.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::header_footer::header_footer(app, ui), a);
    h.run_steps(2);
    h
}

fn disabled(h: &egui_kittest::Harness<'_, WordApp>, label: &str) -> bool {
    h.query_all_by_label_contains(label).next().unwrap_or_else(|| panic!("{label} is on the tab")).accesskit_node().is_disabled()
}

#[test]
fn entering_a_header_selects_the_tab_and_leaving_goes_back() {
    let mut a = WordApp::new(Session::new(Document::from_text("Body")), crate::Services::default());
    a.ui.tab = "View".into();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1600.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::show(app, ui), a);
    h.run_steps(2);
    assert_eq!(h.state().ui.tab, "View");
    h.state_mut().run("insert.createHeader", json!({})).unwrap();
    h.run_steps(2);
    assert_eq!(h.state().ui.tab, "Header & Footer", "selected on entry");
    h.state_mut().run("insert.closeHeader", json!({})).unwrap();
    h.run_steps(2);
    assert_eq!(h.state().ui.tab, "View", "back to the tab that was showing");
}

#[test]
fn link_to_previous_is_off_in_the_first_section_only() {
    let mut a = two_sections();
    a.run("insert.editHeader", json!({"page": 0})).unwrap();
    let h = tab_harness(a);
    assert!(disabled(&h, "Link to Previous"), "section 1 has nothing to link to");
    assert!(disabled(&h, "Go to Header"), "already in the header");
    assert!(!disabled(&h, "Go to Footer"));

    let mut a = two_sections();
    a.run("insert.editHeader", json!({"page": 1})).unwrap();
    let h = tab_harness(a);
    assert!(!disabled(&h, "Link to Previous"), "section 2 can link to section 1");
}

#[test]
fn different_first_page_clicked_in_section_2_changes_section_2() {
    let mut a = two_sections();
    a.run("insert.editHeader", json!({"page": 1})).unwrap();
    let mut h = tab_harness(a);
    h.query_all_by_label_contains("Different First Page").next().expect("the check box").click();
    h.run_steps(2);
    let firsts: Vec<bool> = h.state().session.doc.sections().iter().map(|(_, p)| p.title_page).collect();
    assert_eq!(firsts, vec![false, true]);
}

#[test]
fn document_info_inserts_a_field_in_the_header() {
    let mut a = WordApp::new(Session::new(Document::from_text("Body")), crate::Services::default());
    a.run("insert.createHeader", json!({})).unwrap();
    let wordcraft_doc::StoryRef::Part(id) = a.session.sel.focus.story else { panic!("in the header") };
    let fields = |a: &WordApp| a.session.doc.parts.get(&id).map(|p| format!("{:?}", p.blocks)).unwrap_or_default();
    let before = fields(&a);
    let mut h = tab_harness(a);
    h.query_all_by_label_contains("Document Info").next().expect("Document Info").click();
    h.run_steps(2);
    h.query_all_by_label_contains("File Name").next().expect("File Name").click();
    h.run_steps(2);
    let after = fields(h.state());
    assert_ne!(after, before, "the header changed");
    assert!(after.contains("FILENAME"), "with a FILENAME field");
}
