//! Table of authorities › Mark Citation › Category… (Edit Category): citation categories 1–16 can be
//! renamed, per user, and a table of authorities prints the renamed category as its heading, as in
//! Word. The TA and TOA fields keep the category number.

use crate::{Selection, Session};
use serde_json::json;
use wordcraft_doc::{Path, Pos, StoryRef};

/// Two citations, one in category 1 and one in category 8, marked as Mark Citation marks them,
/// with a paragraph for the table first.
fn brief() -> Session {
    let mut s = Session::new(wordcraft_doc::Document::from_text("TABLE\nDoe v. Roe, 1 F. 2 (1990) holds.\nCity Ord. 12 applies."));
    for (text, category) in [("Doe v. Roe, 1 F. 2 (1990)", 1), ("City Ord. 12", 8)] {
        s.run("select.text", &json!({"text": text})).unwrap();
        s.run("references.markCitation", &json!({"category": category})).unwrap();
    }
    s.sel = Selection::caret(Pos { story: StoryRef::Body, path: Path::top(1), off: 0 });
    s
}

fn names(s: &mut Session) -> Vec<String> {
    let v = s.run("references.categories", &json!({})).unwrap();
    let list = v["categories"].as_array().expect("categories array");
    list.iter()
        .enumerate()
        .map(|(i, c)| {
            assert_eq!(c["category"].as_u64(), Some(i as u64 + 1), "{v}");
            c["name"].as_str().unwrap().to_string()
        })
        .collect()
}

fn lines(s: &Session) -> Vec<String> {
    s.doc.plain_text(StoryRef::Body).lines().map(str::to_string).collect()
}

fn ta_codes(s: &Session) -> Vec<String> {
    let mut out = Vec::new();
    for path in s.doc.para_paths(StoryRef::Body) {
        for o in &s.doc.para(StoryRef::Body, &path).unwrap().objects {
            if let wordcraft_doc::InlineObject::Field { instr, .. } = o {
                out.push(instr.trim().to_string());
            }
        }
    }
    out
}

#[test]
fn categories_list_words_sixteen_names() {
    let mut s = Session::new(wordcraft_doc::Document::from_text(""));
    let want: Vec<String> = ["Cases", "Statutes", "Other Authorities", "Rules", "Treatises", "Regulations", "Constitutional Provisions"]
        .iter()
        .map(|n| n.to_string())
        .chain((8..=16).map(|n| n.to_string()))
        .collect();
    assert_eq!(names(&mut s), want);
}

#[test]
fn a_renamed_category_heads_its_table_and_the_fields_keep_the_number() {
    let mut s = brief();
    let v = s.run("references.editCategory", &json!({"category": 1, "name": "Case Law"})).unwrap();
    assert_eq!(v["category"].as_u64(), Some(1), "{v}");
    assert_eq!(v["name"].as_str(), Some("Case Law"), "{v}");
    let v = s.run("references.editCategory", &json!({"category": 8, "name": "Ordinances"})).unwrap();
    assert_eq!(v["name"].as_str(), Some("Ordinances"), "{v}");
    let n = names(&mut s);
    assert_eq!((n[0].as_str(), n[1].as_str(), n[7].as_str(), n[8].as_str()), ("Case Law", "Statutes", "Ordinances", "9"));

    s.run("references.tableOfAuthorities", &json!({})).unwrap();
    let l = lines(&s);
    assert!(l.iter().any(|x| x == "Case Law"), "{l:?}");
    assert!(l.iter().any(|x| x == "Ordinances"), "{l:?}");
    assert!(!l.iter().any(|x| x == "Cases" || x == "8"), "{l:?}");
    let codes = ta_codes(&s);
    assert!(codes.iter().any(|c| c.starts_with("TA ") && c.contains("\\c 1")), "{codes:?}");
    assert!(codes.iter().any(|c| c.starts_with("TA ") && c.contains("\\c 8")), "{codes:?}");
    assert!(!codes.iter().any(|c| c.contains("Case Law") || c.contains("Ordinances")), "names never go in field codes: {codes:?}");

    // A later rename shows at the next Update Table, replacing the old heading.
    s.run("references.editCategory", &json!({"category": 1, "name": "Judicial Decisions"})).unwrap();
    s.run("references.updateAuthorities", &json!({})).unwrap();
    let l = lines(&s);
    assert!(l.iter().any(|x| x == "Judicial Decisions"), "{l:?}");
    assert!(!l.iter().any(|x| x == "Case Law"), "{l:?}");
}

#[test]
fn renaming_is_a_preference_not_a_document_edit() {
    let mut s = brief();
    let before = s.doc.plain_text(StoryRef::Body);
    let dirty = s.dirty;
    s.run("references.editCategory", &json!({"category": 2, "name": "Codes"})).unwrap();
    assert_eq!(s.doc.plain_text(StoryRef::Body), before);
    assert_eq!(s.dirty, dirty);

    // Saved with the user's preferences, sparse, and read back by a new session.
    let saved = serde_json::to_value(&s.prefs).unwrap();
    assert_eq!(saved["toaCategories"], json!({"2": "Codes"}), "{saved}");
    let mut t = Session::new(wordcraft_doc::Document::from_text(""));
    t.prefs = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(names(&mut t)[1], "Codes");

    // Preferences saved before this feature still load, with Word's names.
    let mut old = saved;
    old.as_object_mut().unwrap().remove("toaCategories");
    t.prefs = serde_json::from_value(old).unwrap();
    assert_eq!(names(&mut t)[1], "Statutes");
}

#[test]
fn reset_and_default_names_keep_the_preference_sparse() {
    let mut s = Session::new(wordcraft_doc::Document::from_text(""));
    s.run("references.editCategory", &json!({"category": 3, "name": "Secondary Sources"})).unwrap();
    s.run("references.editCategory", &json!({"category": 9, "name": "Treaties"})).unwrap();
    let v = s.run("references.editCategory", &json!({"category": 3, "reset": true})).unwrap();
    assert_eq!(v["name"].as_str(), Some("Other Authorities"), "{v}");
    s.run("references.editCategory", &json!({"category": 9, "name": "9"})).unwrap();
    assert_eq!(names(&mut s)[2], "Other Authorities");
    assert_eq!(names(&mut s)[8], "9");
    assert_eq!(serde_json::to_value(&s.prefs).unwrap()["toaCategories"], json!({}));
}

#[test]
fn names_are_cleaned_and_bad_requests_refused() {
    let mut s = Session::new(wordcraft_doc::Document::from_text(""));
    let v = s.run("references.editCategory", &json!({"category": 4, "name": "  Court\tRules\n\u{b}(local) "})).unwrap();
    assert_eq!(v["name"].as_str(), Some("Court Rules (local)"), "{v}");
    let long: String = "é".repeat(300);
    let v = s.run("references.editCategory", &json!({"category": 5, "name": long})).unwrap();
    assert_eq!(v["name"].as_str().unwrap().chars().count(), 255, "{v}");

    for bad in [
        json!({"category": 0, "name": "X"}),
        json!({"category": 17, "name": "X"}),
        json!({"name": "X"}),
        json!({"category": 1, "name": ""}),
        json!({"category": 1, "name": " \t\n "}),
        json!({"category": 1}),
    ] {
        assert!(s.run("references.editCategory", &bad).is_err(), "{bad}");
    }
    assert_eq!(names(&mut s)[0], "Cases", "a refused request changes nothing");
}
