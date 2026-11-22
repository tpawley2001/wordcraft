//! References › Insert Citation lists each source as Word does: the author on the first line,
//! `Title, (Year)` on the second, a placeholder as its tag alone, ordered by author.

use super::references::{CitationEntry, citation_menu_entries};
use super::*;
use egui_kittest::kittest::Queryable;
use wordcraft_doc::{Document, Source, StoryRef};
use wordcraft_engine::Session;

fn src(tag: &str, author: &str, corporate: &str, title: &str, year: &str) -> Source {
    Source { tag: tag.into(), author: author.into(), corporate: corporate.into(), title: title.into(), year: year.into(), ..Default::default() }
}

fn entry(tag: &str, author_line: &str, detail_line: &str) -> CitationEntry {
    CitationEntry { tag: tag.into(), author_line: author_line.into(), detail_line: detail_line.into() }
}

fn doc(sources: Vec<Source>) -> Document {
    let mut d = Document::from_text("Text ");
    d.sources = sources;
    d
}

#[test]
fn citation_entries_are_author_then_title_and_year() {
    let d = doc(vec![src("Smi20", "Smith, John", "", "A Book", "2020")]);
    assert_eq!(citation_menu_entries(&d), vec![entry("Smi20", "Smith, John", "A Book, (2020)")]);
}

#[test]
fn citation_entries_handle_missing_parts_and_corporate_authors() {
    let d = doc(vec![
        src("Who21", "Doe, Jane", "World Health Organization", "Report", "2021"),
        src("Noy", "  Brown, Ann ", "", " No Year ", ""),
        src("Not", "Clark, Bo", "", "", "2019"),
    ]);
    assert_eq!(
        citation_menu_entries(&d),
        vec![
            entry("Noy", "Brown, Ann", "No Year"),
            entry("Not", "Clark, Bo", "(2019)"),
            entry("Who21", "World Health Organization", "Report, (2021)")
        ]
    );
}

#[test]
fn citation_entries_sort_by_author_ignoring_case_and_placeholders_show_their_tag() {
    let d = doc(vec![
        src("Zed1", "zed, Al", "", "B", "2001"),
        src("Placeholder1", "", "", "", ""),
        src("Abe2", "Abe, Kim", "", "Second", "2002"),
        src("Abe1", "abe, Kim", "", "First", "2001"),
        src("Anon", "", "", "Untitled Work", "1999"),
    ]);
    assert_eq!(
        citation_menu_entries(&d),
        vec![
            entry("Abe1", "abe, Kim", "First, (2001)"),
            entry("Abe2", "Abe, Kim", "Second, (2002)"),
            entry("Placeholder1", "Placeholder1", ""),
            entry("Zed1", "zed, Al", "B, (2001)"),
            entry("Anon", "", "Untitled Work, (1999)"),
        ]
    );
}

#[test]
fn the_insert_citation_menu_shows_the_two_line_entry_and_cites_it() {
    let d = doc(vec![src("Smi20", "Smith, John", "", "A Book", "2020")]);
    let mut a = WordApp::new(Session::new(d), crate::Services::default());
    a.run("caret.docEnd", json!({})).unwrap();
    let before = a.session.doc.plain_text(StoryRef::Body);
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1800.0, 400.0))
        .with_context_setup(|ctx| ctx.set_fonts(crate::theme::font_definitions(false, false)))
        .build_ui_state(|ui, app: &mut WordApp| super::references::references(app, ui), a);
    h.run_steps(2);
    h.get_by_label("Insert Citation").click();
    h.run_steps(2);
    assert!(h.query_all_by_label_contains("A Book, (2020)").next().is_some(), "second line is Title, (Year)");
    assert!(h.query_all_by_label_contains("Smith, John — A Book").next().is_none(), "the old one-line label is gone");
    h.get_by_label_contains("A Book, (2020)").click();
    h.run_steps(2);
    let after = h.state().session.doc.plain_text(StoryRef::Body);
    assert_ne!(before, after, "clicking the entry inserts the citation");
}
