//! Insert › Quick Parts › Document Property: a plain-text content control bound to a document
//! property (`w:dataBinding`, ECMA-376 Part 1 §17.5.2.6), kept in step with the property both ways,
//! as in Word. Store ids and xpaths are the ones Word writes in its own files.

use serde_json::{Value, json};
use wordcraft_doc::{ContentControl, ControlKind, StoryRef};

use crate::Session;

const CORE_STORE: &str = "{6C3C8BC8-F283-45AE-878A-BAB7291924A1}";
const APP_STORE: &str = "{6668398D-A668-4E3E-A5EB-62B293D839F1}";

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn session() -> Session {
    Session::new(wordcraft_doc::Document::new())
}

/// Every body control: (title, shown text or "" while the placeholder shows, placeholder showing).
fn controls(s: &Session) -> Vec<(String, String, bool)> {
    s.doc
        .control_ranges(StoryRef::Body)
        .iter()
        .map(|r| {
            let c: &ContentControl = &r.control;
            let text = if c.showing_placeholder { String::new() } else { s.doc.control_text(r) };
            (c.title.clone(), text, c.showing_placeholder)
        })
        .collect()
}

fn binding(s: &Session, k: usize) -> String {
    let rs = s.doc.control_ranges(StoryRef::Body);
    rs[k].control.extra.iter().find(|x| x.starts_with("<w:dataBinding")).cloned().unwrap_or_default()
}

/// (param, menu name, store, xpath's last step's local name)
const PROPS: [(&str, &str, &str, &str); 9] = [
    ("author", "Author", CORE_STORE, "creator[1]"),
    ("category", "Category", CORE_STORE, "category[1]"),
    ("comments", "Comments", CORE_STORE, "description[1]"),
    ("company", "Company", APP_STORE, "Company[1]"),
    ("keywords", "Keywords", CORE_STORE, "keywords[1]"),
    ("manager", "Manager", APP_STORE, "Manager[1]"),
    ("status", "Status", CORE_STORE, "contentStatus[1]"),
    ("subject", "Subject", CORE_STORE, "subject[1]"),
    ("title", "Title", CORE_STORE, "title[1]"),
];

#[test]
fn each_property_inserts_a_bound_plain_text_control_titled_with_the_menu_name() {
    for (param, name, store, leaf) in PROPS {
        let mut s = session();
        run(&mut s, "insert.documentProperty", json!({"property": param}));
        let rs = s.doc.control_ranges(StoryRef::Body);
        assert_eq!(rs.len(), 1, "{param}");
        assert_eq!(rs[0].control.title, name, "{param}");
        assert!(matches!(rs[0].control.kind, ControlKind::Text { multi_line: false }), "{param}");
        let b = binding(&s, 0);
        assert!(b.contains(&format!("w:storeItemID=\"{store}\"")), "{param}: {b}");
        assert!(b.contains(&format!(":{leaf}\"")), "{param}: {b}");
        // Empty property: the placeholder shows, [Name].
        assert_eq!(controls(&s), vec![(name.to_string(), String::new(), true)], "{param}");
        assert_eq!(rs[0].control.placeholder_shown(), format!("[{name}]"), "{param}");
    }
}

#[test]
fn an_unknown_property_is_refused_and_inserts_nothing() {
    let mut s = session();
    assert!(s.run("insert.documentProperty", &json!({"property": "colour"})).is_err());
    assert!(s.run("insert.documentProperty", &json!({})).is_err());
    assert!(controls(&s).is_empty());
}

#[test]
fn the_control_shows_the_current_value() {
    let mut s = session();
    run(&mut s, "file.properties", json!({"title": "Annual Report", "company": "Contoso"}));
    run(&mut s, "insert.documentProperty", json!({"property": "title"}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "text.insert", json!({"text": " by "}));
    run(&mut s, "insert.documentProperty", json!({"property": "company"}));
    assert_eq!(
        controls(&s),
        vec![("Title".to_string(), "Annual Report".to_string(), false), ("Company".to_string(), "Contoso".to_string(), false)]
    );
}

#[test]
fn changing_the_property_changes_every_bound_control() {
    let mut s = session();
    run(&mut s, "insert.documentProperty", json!({"property": "title"}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "text.insert", json!({"text": " and "}));
    run(&mut s, "insert.documentProperty", json!({"property": "title"}));
    run(&mut s, "file.properties", json!({"title": "Q3 Plan"}));
    let texts: Vec<String> = controls(&s).into_iter().map(|c| c.1).collect();
    assert_eq!(texts, ["Q3 Plan", "Q3 Plan"]);
    // Emptied again: both show the placeholder.
    run(&mut s, "file.properties", json!({"title": ""}));
    assert!(controls(&s).iter().all(|c| c.2 && c.1.is_empty()));
}

#[test]
fn typing_in_a_bound_control_sets_the_property_and_the_other_controls() {
    let mut s = session();
    run(&mut s, "insert.documentProperty", json!({"property": "subject"}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "text.insert", json!({"text": " / "}));
    run(&mut s, "insert.documentProperty", json!({"property": "subject"}));
    // The caret is in the second control, which shows its placeholder: typing replaces it.
    run(&mut s, "text.insert", json!({"text": "Budget"}));
    assert_eq!(s.doc.core.subject, "Budget");
    let texts: Vec<String> = controls(&s).into_iter().map(|c| c.1).collect();
    assert_eq!(texts, ["Budget", "Budget"]);
    // One undo takes the typing back: property and both controls.
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(s.doc.core.subject, "");
    assert!(controls(&s).iter().all(|c| c.2));
}

#[test]
fn company_and_manager_are_document_properties_too() {
    let mut s = session();
    run(&mut s, "file.properties", json!({"company": "Fabrikam", "manager": "Ana"}));
    run(&mut s, "insert.documentProperty", json!({"property": "manager"}));
    assert_eq!(controls(&s)[0].1, "Ana");
    run(&mut s, "text.insert", json!({"text": "Bo"}));
    // Typing at the caret inside the control adds to its text; the property follows.
    let shown = controls(&s)[0].1.clone();
    assert!(shown.contains("Bo") && shown.contains("Ana"), "{shown}");
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "insert.documentProperty", json!({"property": "manager"}));
    let texts: Vec<String> = controls(&s).into_iter().map(|c| c.1).collect();
    assert!(texts.iter().all(|t| *t == shown), "{texts:?}");
}

#[test]
fn a_bound_control_shows_the_property_when_the_document_is_opened() {
    // A control whose text disagrees with the property (edited by another program): Word shows the property.
    let mut s = session();
    run(&mut s, "file.properties", json!({"title": "Old"}));
    run(&mut s, "insert.documentProperty", json!({"property": "keywords"}));
    run(&mut s, "insert.documentProperty", json!({"property": "title"}));
    let mut doc = s.doc.clone();
    doc.core.title = "New".to_string();
    doc.core.keywords = "alpha; beta".to_string();
    let s2 = Session::new(doc);
    let mut texts: Vec<(String, String)> = controls(&s2).into_iter().map(|c| (c.0, c.1)).collect();
    texts.sort();
    assert_eq!(texts, [("Keywords".to_string(), "alpha; beta".to_string()), ("Title".to_string(), "New".to_string())]);
}

#[test]
fn a_binding_written_with_the_other_prefix_order_is_recognised() {
    // Word files use both `ns0 = dc, ns1 = cp` and the reverse: the local names and the store decide.
    let mut s = session();
    run(&mut s, "developer.plainText", json!({"title": "Title"}));
    {
        let ranges = s.doc.control_ranges(StoryRef::Body);
        assert_eq!(ranges.len(), 1);
    }
    let reversed = format!(
        "<w:dataBinding w:prefixMappings=\"xmlns:ns0='http://schemas.openxmlformats.org/package/2006/metadata/core-properties' xmlns:ns1='http://purl.org/dc/elements/1.1/'\" w:xpath=\"/ns0:coreProperties[1]/ns1:title[1]\" w:storeItemID=\"{CORE_STORE}\"/>"
    );
    let mut doc = s.doc.clone();
    push_extra(&mut doc, &reversed);
    doc.core.title = "Spring".to_string();
    let s2 = Session::new(doc);
    assert_eq!(controls(&s2)[0].1, "Spring");
}

/// Adds a raw element to the first body control's kept `extra` elements.
pub(crate) fn push_extra(doc: &mut wordcraft_doc::Document, xml: &str) {
    for path in doc.para_paths(StoryRef::Body) {
        let Ok(p) = doc.para_mut(StoryRef::Body, &path) else { continue };
        for o in p.objects.iter_mut() {
            if let wordcraft_doc::InlineObject::ControlStart { control } = o {
                control.extra.push(xml.to_string());
                return;
            }
        }
    }
    panic!("no control");
}
