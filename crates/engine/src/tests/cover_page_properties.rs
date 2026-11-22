//! Insert › Quick Parts › Document Property, the six cover-page properties: content controls bound to the
//! document's cover-page properties custom XML store (`CoverPageProperties`,
//! `http://schemas.microsoft.com/office/2006/coverPageProps`), kept in step both ways and saved to DOCX, as in Word.

use serde_json::{Value, json};
use wordcraft_doc::{ControlKind, StoryRef};

use crate::Session;

const COVER_STORE: &str = "{55AF091B-3C7A-41E3-B477-F2FDAA23CFDA}";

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
            let c = &r.control;
            let text = if c.showing_placeholder { String::new() } else { s.doc.control_text(r) };
            (c.title.clone(), text, c.showing_placeholder)
        })
        .collect()
}

/// (param, menu name, element)
const PROPS: [(&str, &str, &str); 6] = [
    ("abstract", "Abstract", "Abstract"),
    ("companyAddress", "Company Address", "CompanyAddress"),
    ("companyEmail", "Company E-mail", "CompanyEmail"),
    ("companyFax", "Company Fax", "CompanyFax"),
    ("companyPhone", "Company Phone", "CompanyPhone"),
    ("publishDate", "Publish Date", "PublishDate"),
];

#[test]
fn each_cover_property_inserts_a_control_bound_to_the_cover_page_store() {
    for (param, name, element) in PROPS {
        let mut s = session();
        run(&mut s, "insert.documentProperty", json!({"property": param}));
        let rs = s.doc.control_ranges(StoryRef::Body);
        assert_eq!(rs.len(), 1, "{param}");
        assert_eq!(rs[0].control.title, name, "{param}");
        if param == "publishDate" {
            assert!(matches!(rs[0].control.kind, ControlKind::Date { .. }), "{param} is a date picker");
        } else {
            assert!(matches!(rs[0].control.kind, ControlKind::Text { .. }), "{param} is plain text");
        }
        let b = rs[0].control.extra.iter().find(|x| x.starts_with("<w:dataBinding")).cloned().unwrap_or_default();
        assert!(b.contains(COVER_STORE), "{param}: {b}");
        assert!(b.contains("http://schemas.microsoft.com/office/2006/coverPageProps"), "{param}: {b}");
        assert!(b.contains(&format!("CoverPageProperties[1]/ns0:{element}[1]")), "{param}: {b}");
        assert_eq!(controls(&s), vec![(name.to_string(), String::new(), true)], "{param}");
        assert_eq!(rs[0].control.placeholder_shown(), format!("[{name}]"), "{param}");
    }
}

#[test]
fn file_properties_sets_a_cover_property_and_every_bound_control_shows_it() {
    let mut s = session();
    run(&mut s, "insert.documentProperty", json!({"property": "companyPhone"}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "text.insert", json!({"text": " / "}));
    run(&mut s, "insert.documentProperty", json!({"property": "companyPhone"}));
    run(&mut s, "file.properties", json!({"companyPhone": "555-0100"}));
    let texts: Vec<String> = controls(&s).into_iter().map(|c| c.1).collect();
    assert_eq!(texts, ["555-0100", "555-0100"]);
    let r = run(&mut s, "file.properties", json!({}));
    assert_eq!(r["companyPhone"], "555-0100", "{r}");
    run(&mut s, "file.properties", json!({"companyPhone": ""}));
    assert!(controls(&s).iter().all(|c| c.2), "emptied: placeholders again");
}

#[test]
fn typing_in_a_cover_property_control_updates_the_other_one_in_one_undo_step() {
    let mut s = session();
    run(&mut s, "insert.documentProperty", json!({"property": "abstract"}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "text.insert", json!({"text": " - "}));
    run(&mut s, "insert.documentProperty", json!({"property": "abstract"}));
    run(&mut s, "text.insert", json!({"text": "Summary"}));
    let texts: Vec<String> = controls(&s).into_iter().map(|c| c.1).collect();
    assert_eq!(texts, ["Summary", "Summary"]);
    assert_eq!(run(&mut s, "file.properties", json!({}))["abstract"], "Summary");
    run(&mut s, "edit.undo", json!({}));
    assert!(controls(&s).iter().all(|c| c.2));
    assert_eq!(run(&mut s, "file.properties", json!({}))["abstract"], "");
}

#[test]
fn cover_properties_survive_a_docx_round_trip() {
    let mut s = session();
    run(
        &mut s,
        "file.properties",
        json!({"abstract": "A short abstract", "companyAddress": "1 Main St", "companyEmail": "info@example.com", "companyFax": "555-0199", "companyPhone": "555-0100", "publishDate": "2026-11-21"}),
    );
    run(&mut s, "insert.documentProperty", json!({"property": "companyEmail"}));
    let bytes = wordcraft_docx::write(&s.doc).unwrap();
    let back = wordcraft_docx::read(&bytes).unwrap();
    let mut s2 = Session::new(back);
    let r = run(&mut s2, "file.properties", json!({}));
    for (k, v) in [
        ("abstract", "A short abstract"),
        ("companyAddress", "1 Main St"),
        ("companyEmail", "info@example.com"),
        ("companyFax", "555-0199"),
        ("companyPhone", "555-0100"),
        ("publishDate", "2026-11-21"),
    ] {
        assert_eq!(r[k], v, "{k}: {r}");
    }
    assert_eq!(controls(&s2), vec![("Company E-mail".to_string(), "info@example.com".to_string(), false)]);
    // Saved again: still one store, same values.
    let again = wordcraft_docx::read(&wordcraft_docx::write(&s2.doc).unwrap()).unwrap();
    let mut s3 = Session::new(again);
    assert_eq!(run(&mut s3, "file.properties", json!({}))["abstract"], "A short abstract");
}

#[test]
fn the_publish_date_control_shows_the_date_as_word_does() {
    let mut s = session();
    run(&mut s, "file.properties", json!({"publishDate": "2026-03-07"}));
    run(&mut s, "insert.documentProperty", json!({"property": "publishDate"}));
    assert_eq!(controls(&s)[0].1, "3/7/2026");
    assert!(s.run("file.properties", &json!({"publishDate": "next week"})).is_err());
}
