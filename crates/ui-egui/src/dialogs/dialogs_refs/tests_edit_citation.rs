//! Right-click a citation › Edit Citation: opens on the field's pages and suppress switches; OK
//! rewrites the field.

use serde_json::json;
use wordcraft_doc::{Document, StoryRef};
use wordcraft_engine::Session;

use super::*;
use crate::Services;

fn cited() -> WordApp {
    let mut a = WordApp::new(Session::new(Document::new()), Services::default());
    a.run("references.sources", json!({"add": {"tag": "Smi06", "kind": "book", "author": "Smith, John", "title": "Rivers", "year": "2006"}}))
        .unwrap();
    a.run("references.citation", json!({"tag": "Smi06", "pages": "5"})).unwrap();
    a
}

#[test]
fn edit_citation_opens_with_the_fields_values_and_ok_changes_it() {
    let mut a = cited();
    a.run("ui.dialog", json!({"name": "editCitation"})).unwrap();
    let Some(Dialog::EditCitation { form }) = &mut a.dialog else { panic!("no Edit Citation dialog: {:?}", a.dialog) };
    assert_eq!((form.tag.as_str(), form.pages.as_str(), form.author, form.year, form.title), ("Smi06", "5", false, false, false));
    let before = a.session.doc.plain_text(StoryRef::Body);
    form.year = true;
    let params = form.params();
    a.dialog = None;
    a.run("references.editCitation", params).unwrap();
    let after = a.session.doc.plain_text(StoryRef::Body);
    assert_ne!(after, before);
    assert!(!after.contains("2006") && after.contains("Smith"), "{after}");
}

#[test]
fn edit_citation_does_not_open_without_a_citation() {
    let mut a = WordApp::new(Session::new(Document::from_text("Plain text")), Services::default());
    let _ = a.run("ui.dialog", json!({"name": "editCitation"}));
    assert!(!matches!(a.dialog, Some(Dialog::EditCitation { .. })));
}
