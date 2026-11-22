//! The Header & Footer contextual tab (from storytold/wordcraft#3367): shown while a header or
//! footer is edited, with Word's groups, and its section options act on the edited header's
//! section.

use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_doc::Document;
use wordcraft_engine::Session;

/// "One" in section 1, "Two" in section 2 (a Next Page break between them).
fn two_sections() -> Session {
    let mut s = Session::new(Document::from_text("One\nTwo"));
    s.run("caret.docStart", &json!({})).unwrap();
    s.run("caret.end", &json!({})).unwrap();
    s.run("layout.break", &json!({"kind": "nextPage"})).unwrap();
    assert_eq!(s.doc.sections().len(), 2);
    s
}

#[test]
fn the_tab_shows_while_a_header_or_footer_is_edited() {
    let mut s = Session::new(Document::from_text("Body"));
    assert!(!contextual_tabs(&s).contains(&"Header & Footer"));
    s.run("insert.createHeader", &json!({})).unwrap();
    assert!(s.in_header_footer());
    assert!(contextual_tabs(&s).contains(&"Header & Footer"));
    s.run("insert.closeHeader", &json!({})).unwrap();
    assert!(!contextual_tabs(&s).contains(&"Header & Footer"));
    s.run("insert.createFooter", &json!({})).unwrap();
    assert!(contextual_tabs(&s).contains(&"Header & Footer"), "a footer shows it too");
}

#[test]
fn the_tab_has_words_controls() {
    let mut a = WordApp::new(Session::new(Document::from_text("Body")), crate::Services::default());
    a.run("insert.createHeader", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(2400.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::header_footer::header_footer(app, ui), a);
    h.run_steps(2);
    for name in [
        "Header",
        "Footer",
        "Page Number",
        "Date & Time",
        "Document Info",
        "Quick Parts",
        "Pictures",
        "Go to Header",
        "Go to Footer",
        "Previous",
        "Next",
        "Link to Previous",
        "Different First Page",
        "Different Odd & Even Pages",
        "Show Document Text",
        "Header from Top",
        "Footer from Bottom",
        "Insert Alignment Tab",
        "Close Header and Footer",
    ] {
        assert!(h.query_all_by_label_contains(name).next().is_some(), "{name} is on the tab");
    }
}

#[test]
fn close_header_and_footer_on_the_tab_leaves_the_header() {
    let mut a = WordApp::new(Session::new(Document::from_text("Body")), crate::Services::default());
    a.run("insert.createHeader", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(2400.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::header_footer::header_footer(app, ui), a);
    h.run_steps(2);
    h.query_all_by_label_contains("Close Header and Footer").next().expect("the Close button").click();
    h.run_steps(2);
    assert!(!h.state().session.in_header_footer());
}

/// #3367's wrong-section bug: Different First Page from section 2's header turns it on for
/// section 2, not for the section at the header story's block index.
#[test]
fn different_first_page_acts_on_the_edited_headers_section() {
    let mut s = two_sections();
    // Page 1 (0-based) is section 2's first page.
    s.run("insert.createHeader", &json!({"page": 1})).unwrap();
    assert!(s.in_header_footer());
    s.run("layout.differentFirstPage", &json!({})).unwrap();
    let firsts: Vec<bool> = s.doc.sections().iter().map(|(_, p)| p.title_page).collect();
    assert_eq!(firsts, vec![false, true]);
}

/// Go to Footer from a header lands in that section's footer.
#[test]
fn go_to_footer_moves_to_the_footer() {
    let mut a = WordApp::new(Session::new(Document::from_text("Body")), crate::Services::default());
    a.run("insert.createHeader", json!({})).unwrap();
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(2400.0, 300.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::header_footer::header_footer(app, ui), a);
    h.run_steps(2);
    let story = |a: &WordApp| a.session.sel.focus.story;
    let in_header = story(h.state());
    h.query_all_by_label_contains("Go to Footer").next().expect("Go to Footer").click();
    h.run_steps(2);
    assert!(h.state().session.in_header_footer(), "still editing headers and footers");
    assert_ne!(story(h.state()), in_header, "now in the footer");
}
