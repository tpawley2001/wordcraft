//! Insert Table of Authorities opens Word's dialog: Category (All), Use passim and Keep
//! original formatting checked, dotted tab leader; OK inserts with those options.

use serde_json::json;
use wordcraft_doc::{InlineObject, StoryRef};
use wordcraft_engine::Session;

use super::*;
use crate::Services;

fn app(text: &str) -> WordApp {
    WordApp::new(Session::new(wordcraft_doc::Document::from_text(text)), Services::default())
}

fn form(a: &WordApp) -> RefsDialog {
    match &a.dialog {
        Some(Dialog::Refs(d)) => (**d).clone(),
        d => panic!("no references dialog: {d:?}"),
    }
}

fn toa_instrs(a: &WordApp) -> Vec<String> {
    let doc = &a.session.doc;
    doc.para_paths(StoryRef::Body)
        .iter()
        .filter_map(|p| doc.para(StoryRef::Body, p))
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| match o {
            InlineObject::Field { instr, .. } if instr.starts_with("TOA") => Some(instr.clone()),
            _ => None,
        })
        .collect()
}

fn marked() -> WordApp {
    let mut a = app("Doe v. Roe, 123 So. 3d 456 (Ala. 2020) holds.\nAla. Code § 1-2-3 (1975) applies.");
    for (text, category) in [("Doe v. Roe, 123 So. 3d 456 (Ala. 2020)", 1), ("Ala. Code § 1-2-3 (1975)", 2)] {
        a.run("select.text", json!({"text": text})).unwrap();
        a.run("references.markCitation", json!({"long": text, "short": text, "category": category})).unwrap();
    }
    a.run("caret.docStart", json!({})).unwrap();
    a
}

#[test]
fn insert_table_of_authorities_opens_the_dialog_with_words_defaults() {
    let mut a = marked();
    assert_eq!(a.run("references.tableOfAuthorities", json!({})).unwrap(), json!({"pending": "tableOfAuthorities"}));
    let f = form(&a);
    assert_eq!(f.name(), "tableOfAuthorities");
    assert_eq!(f.title(), "Table of Authorities");
    let v = serde_json::to_value(&f).unwrap();
    assert_eq!((&v["category"], &v["passim"], &v["keepFormatting"], &v["leader"]), (&json!(0), &json!(true), &json!(true), &json!("dot")), "{v}");
    assert!(toa_instrs(&a).is_empty(), "nothing is inserted before OK");
}

#[test]
fn dialog_options_reach_the_inserted_fields() {
    // What OK sends for: Category All, Use passim on, Keep original formatting off, no leader.
    let mut a = marked();
    a.run("references.tableOfAuthorities", json!({"category": 0, "passim": true, "keepFormatting": false, "tabLeader": "none"})).unwrap();
    assert_eq!(toa_instrs(&a), ["TOA \\h \\c \"1\" \\p \\f".to_string(), "TOA \\h \\c \"2\" \\p \\f".to_string()]);
    // Category Statutes only, defaults otherwise.
    let mut a = marked();
    a.run("references.tableOfAuthorities", json!({"category": 2, "passim": true, "keepFormatting": true, "tabLeader": "dot"})).unwrap();
    assert_eq!(toa_instrs(&a), ["TOA \\h \\c \"2\" \\p".to_string()]);
}
