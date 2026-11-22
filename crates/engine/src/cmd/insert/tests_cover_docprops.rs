//! Insert › Cover Page: the title, subtitle and author are plain text content controls bound to
//! the Title, Subject and Author document properties (ECMA-376 Part 1 §17.5.2.6 `w:dataBinding`,
//! §17.5.2.44 `w:text`) and the date is a date control (§17.5.2.7), as on Word's own cover pages.

use serde_json::{Value, json};
use wordcraft_doc::{ControlKind, Document, StoryRef};

use crate::Session;

const CORE_STORE: &str = "{6C3C8BC8-F283-45AE-878A-BAB7291924A1}";

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn session(author: &str) -> Session {
    let mut s = Session::new(Document::from_text("Body text"));
    s.author = author.to_string();
    s
}

/// The cover's inline controls (not the Cover Pages block): (title, shown text or "" while the
/// placeholder shows, placeholder showing).
fn items(doc: &Document) -> Vec<(String, String, bool)> {
    doc.control_ranges(StoryRef::Body)
        .iter()
        .filter(|r| !matches!(r.control.kind, ControlKind::Gallery { .. }))
        .map(|r| {
            let c = &r.control;
            let text = if c.showing_placeholder { String::new() } else { doc.control_text(r) };
            (c.title.clone(), text, c.showing_placeholder)
        })
        .collect()
}

fn binding(doc: &Document, title: &str) -> String {
    let rs = doc.control_ranges(StoryRef::Body);
    let r = rs.iter().find(|r| r.control.title == title).unwrap_or_else(|| panic!("no {title} control"));
    r.control.extra.iter().find(|x| x.starts_with("<w:dataBinding")).cloned().unwrap_or_default()
}

fn t(a: &str, b: &str, c: bool) -> (String, String, bool) {
    (a.to_string(), b.to_string(), c)
}

#[test]
fn the_cover_shows_the_properties_in_bound_controls() {
    let mut s = session("");
    run(&mut s, "file.properties", json!({"title": "Annual Report", "subject": "Fiscal 2026", "author": "Ana Lee"}));
    run(&mut s, "insert.coverPage", json!({}));
    let it = items(&s.doc);
    assert_eq!(it.len(), 4, "{it:?}");
    assert_eq!(&it[..3], &[t("Title", "Annual Report", false), t("Subtitle", "Fiscal 2026", false), t("Author", "Ana Lee", false)]);
    assert_eq!(it[3].0, "Date");
    for (title, leaf) in [("Title", "title[1]"), ("Subtitle", "subject[1]"), ("Author", "creator[1]")] {
        let b = binding(&s.doc, title);
        assert!(b.contains(&format!("w:storeItemID=\"{CORE_STORE}\"")), "{title}: {b}");
        assert!(b.contains(&format!(":{leaf}\"")), "{title}: {b}");
    }
    for r in s.doc.control_ranges(StoryRef::Body) {
        match r.control.title.as_str() {
            "Title" | "Subtitle" | "Author" => assert!(matches!(r.control.kind, ControlKind::Text { multi_line: false })),
            "Date" => match &r.control.kind {
                ControlKind::Date { full_date, format, .. } => {
                    assert_eq!(format, "MMMM d, yyyy");
                    assert!(full_date.len() >= 10 && full_date.as_bytes()[4] == b'-', "{full_date}");
                }
                k => panic!("Date is {k:?}"),
            },
            _ => {}
        }
    }
}

#[test]
fn empty_properties_show_the_placeholders_and_the_text_is_unchanged() {
    let mut s = session("");
    run(&mut s, "insert.coverPage", json!({}));
    let it = items(&s.doc);
    assert_eq!(&it[..3], &[t("Title", "", true), t("Subtitle", "", true), t("Author", "", true)]);
    let rs = s.doc.control_ranges(StoryRef::Body);
    let shown: Vec<&str> = rs.iter().filter(|r| r.control.showing_placeholder).map(|r| r.control.placeholder_shown()).collect();
    assert_eq!(shown, ["Document Title", "Document subtitle", "Author"]);
    let text = s.doc.plain_text(StoryRef::Body);
    assert!(text.contains("Document Title") && text.contains("Document subtitle"), "{text}");
}

#[test]
fn the_user_name_becomes_the_author_when_there_is_none() {
    let mut s = session("Ana Lee");
    run(&mut s, "insert.coverPage", json!({}));
    assert_eq!(s.doc.core.creator, "Ana Lee");
    assert_eq!(items(&s.doc)[2], t("Author", "Ana Lee", false));
    // An Author already set wins over the user name.
    let mut s = session("Ana Lee");
    run(&mut s, "file.properties", json!({"author": "Bo Chen"}));
    run(&mut s, "insert.coverPage", json!({}));
    assert_eq!(items(&s.doc)[2], t("Author", "Bo Chen", false));
}

#[test]
fn parameters_set_the_properties_and_one_undo_takes_both_back() {
    let mut s = session("");
    run(&mut s, "insert.coverPage", json!({"title": "Q3 Plan", "subtitle": "Draft", "author": "Kai"}));
    assert_eq!((s.doc.core.title.as_str(), s.doc.core.subject.as_str(), s.doc.core.creator.as_str()), ("Q3 Plan", "Draft", "Kai"));
    assert_eq!(&items(&s.doc)[..3], &[t("Title", "Q3 Plan", false), t("Subtitle", "Draft", false), t("Author", "Kai", false)]);
    run(&mut s, "edit.undo", json!({}));
    assert!(items(&s.doc).is_empty());
    assert_eq!((s.doc.core.title.as_str(), s.doc.core.subject.as_str(), s.doc.core.creator.as_str()), ("", "", ""));
}

#[test]
fn the_cover_and_the_properties_stay_in_step() {
    let mut s = session("");
    run(&mut s, "insert.coverPage", json!({}));
    run(&mut s, "file.properties", json!({"title": "Budget"}));
    assert_eq!(items(&s.doc)[0], t("Title", "Budget", false));
    // A second Title control elsewhere follows the cover's.
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "insert.documentProperty", json!({"property": "title"}));
    run(&mut s, "file.properties", json!({"title": "Budget 2027"}));
    let titles: Vec<String> = items(&s.doc).into_iter().filter(|c| c.0 == "Title").map(|c| c.1).collect();
    assert_eq!(titles, ["Budget 2027", "Budget 2027"]);
}

#[test]
fn the_controls_save_and_open_again() {
    let mut s = session("");
    run(&mut s, "insert.coverPage", json!({"title": "Annual Report", "author": "Ana Lee"}));
    let back = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
    let it = items(&back);
    assert_eq!(it.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["Title", "Subtitle", "Author", "Date"]);
    assert_eq!((it[0].1.as_str(), it[2].1.as_str(), it[1].2), ("Annual Report", "Ana Lee", true));
    assert!(binding(&back, "Title").contains(":title[1]\""));
    assert!(matches!(
        back.control_ranges(StoryRef::Body).iter().find(|r| r.control.title == "Date").map(|r| &r.control.kind),
        Some(ControlKind::Date { .. })
    ));
}
