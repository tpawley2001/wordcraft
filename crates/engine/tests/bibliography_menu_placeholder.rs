//! References › Bibliography menu entries (a titled list, or the list alone) and Insert Citation ›
//! Add New Placeholder…: the next free `PlaceholderN` tag, and a citation of a source that has only
//! a tag shows that tag.

use serde_json::{Value, json};
use wordcraft_doc::{Document, InlineObject, Source};
use wordcraft_engine::Session;
use wordcraft_engine::cmd::citations::next_placeholder_tag;

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.run(id, &params).unwrap_or_else(|e| panic!("{id}: {e}"))
}

fn cited() -> Session {
    let mut d = Document::from_text("Text ");
    d.sources.push(Source { tag: "Smi20".into(), author: "Smith, John".into(), title: "A Book".into(), year: "2020".into(), ..Default::default() });
    let mut s = Session::new(d);
    s.view.proofing = false;
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "references.citation", json!({"tag": "Smi20"}));
    run(&mut s, "text.newParagraph", json!({}));
    s
}

fn headings(s: &Session) -> Vec<String> {
    s.doc.body.iter().filter_map(|b| b.as_para()).filter(|p| p.props.style.as_deref() == Some("Heading1")).map(|p| p.plain_text()).collect()
}

fn citation_results(s: &Session) -> Vec<String> {
    s.doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| &p.objects)
        .filter_map(|o| match o {
            InlineObject::Field { instr, result, .. } if instr.trim_start().starts_with("CITATION") => Some(result.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn works_cited_puts_its_heading_over_the_list() {
    let mut s = cited();
    run(&mut s, "references.bibliography", json!({"title": "Works Cited"}));
    assert_eq!(headings(&s), vec!["Works Cited".to_string()]);
}

#[test]
fn insert_bibliography_has_no_heading() {
    let mut s = cited();
    run(&mut s, "references.bibliography", json!({"title": ""}));
    assert!(headings(&s).is_empty(), "{:?}", headings(&s));
}

#[test]
fn the_next_placeholder_tag_is_the_first_free_one() {
    assert_eq!(next_placeholder_tag(&Document::new()), "Placeholder1");
    let mut d = Document::new();
    for tag in ["Placeholder1", "Placeholder2"] {
        d.sources.push(Source { tag: tag.into(), ..Default::default() });
    }
    assert_eq!(next_placeholder_tag(&d), "Placeholder3");
    let mut gap = Document::new();
    gap.sources.push(Source { tag: "Placeholder2".into(), ..Default::default() });
    assert_eq!(next_placeholder_tag(&gap), "Placeholder1", "the first free number");
}

#[test]
fn a_placeholder_citation_shows_its_tag() {
    let mut s = Session::new(Document::from_text("Claim "));
    s.view.proofing = false;
    run(&mut s, "references.citationStyle", json!({"style": "APA"}));
    run(&mut s, "caret.docEnd", json!({}));
    run(&mut s, "references.citation", json!({"source": {"tag": "Placeholder1"}}));
    assert_eq!(s.doc.sources.len(), 1);
    assert_eq!(citation_results(&s), vec!["(Placeholder1)".to_string()]);
    // Another style still shows the tag.
    run(&mut s, "references.citationStyle", json!({"style": "MLA"}));
    let after = citation_results(&s);
    assert!(after.len() == 1 && after[0].contains("Placeholder1"), "{after:?}");
}
