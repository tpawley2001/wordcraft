//! References › Table of Contents gallery items, as in Word: Automatic Table 1 and 2 are both
//! three-level tables (titled `Contents` and `Table of Contents`), Manual Table is a typed table with
//! no field, the document's own `tblOfContents` building blocks insert by name (ECMA-376 §17.12,
//! ST_DocPartGallery §17.18.15), and Remove Table of Contents takes a manual table away too.

use serde_json::{Value, json};
use wordcraft_doc::{Block, BuildingBlock, Document, InlineObject, Paragraph};
use wordcraft_engine::Session;

fn para_mut(b: &mut std::sync::Arc<Block>) -> &mut Paragraph {
    match std::sync::Arc::make_mut(b) {
        Block::Para(p) => p,
        Block::Table(_) | Block::SubDocument(_) => panic!("a paragraph"),
    }
}

fn run(s: &mut Session, id: &str, params: Value) -> Value {
    s.run(id, &params).unwrap_or_else(|e| panic!("{id} {params}: {e:?}"))
}

/// A document with three headings and a body paragraph, caret at the start of the first heading.
fn doc() -> Session {
    let mut d = Document::from_text("Intro\nChapter\nSection\nDetail\nBody text");
    let styles = [Some("Title"), Some("Heading1"), Some("Heading2"), Some("Heading3"), None];
    for (k, b) in d.body.iter_mut().enumerate() {
        para_mut(b).props.style = styles[k].map(str::to_string);
    }
    let mut s = Session::new(d);
    s.view.proofing = false;
    run(&mut s, "caret.docStart", json!({}));
    run(&mut s, "caret.paraDown", json!({}));
    s
}

/// (style, plain text) of every body paragraph.
fn paras(s: &Session) -> Vec<(String, String)> {
    s.doc.body.iter().filter_map(|b| b.as_para()).map(|p| (p.props.style.clone().unwrap_or_default(), p.plain_text())).collect()
}

fn toc_instrs(s: &Session) -> Vec<String> {
    s.doc
        .body
        .iter()
        .filter_map(|b| b.as_para())
        .flat_map(|p| &p.objects)
        .filter_map(|o| match o {
            InlineObject::Field { instr, .. } if instr.trim_start().starts_with("TOC") => Some(instr.trim().to_string()),
            _ => None,
        })
        .collect()
}

fn titles(s: &Session) -> Vec<String> {
    paras(s).into_iter().filter(|(st, _)| st == "TOCHeading").map(|(_, t)| t).collect()
}

#[test]
fn both_automatic_tables_are_three_levels_and_differ_only_in_the_title() {
    for (title, want) in [("Contents", "Contents"), ("Table of Contents", "Table of Contents")] {
        let mut s = doc();
        run(&mut s, "references.toc", json!({"levels": 3, "title": title}));
        assert_eq!(titles(&s), [want]);
        let instrs = toc_instrs(&s);
        assert_eq!(instrs.len(), 1, "{instrs:?}");
        assert!(instrs[0].contains("\\o \"1-3\""), "{instrs:?}");
        let entries: Vec<String> = paras(&s).into_iter().filter(|(st, _)| st.starts_with("TOC") && st != "TOCHeading").map(|(st, _)| st).collect();
        assert_eq!(entries, ["TOC1", "TOC2", "TOC3"], "Heading 1-3 listed, one entry each");
    }
}

const MANUAL: [(&str, &str); 6] = [
    ("TOC1", "Type chapter title (level 1)\t1"),
    ("TOC2", "Type chapter title (level 2)\t2"),
    ("TOC3", "Type chapter title (level 3)\t3"),
    ("TOC1", "Type chapter title (level 1)\t4"),
    ("TOC2", "Type chapter title (level 2)\t5"),
    ("TOC3", "Type chapter title (level 3)\t6"),
];

#[test]
fn manual_table_is_typed_text_with_no_field() {
    let mut s = doc();
    let before = paras(&s);
    run(&mut s, "references.manualToc", json!({}));
    let after = paras(&s);
    assert_eq!(after.len(), before.len() + 7, "{after:?}");
    let k = after.iter().position(|(st, _)| st == "TOCHeading").expect("a TOC Heading title");
    assert_eq!(after[k].1, "Table of Contents");
    let entries: Vec<(&str, &str)> = after[k + 1..k + 7].iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    assert_eq!(entries, MANUAL);
    assert!(toc_instrs(&s).is_empty(), "no TOC field");
    let rest: Vec<_> = after.iter().filter(|(st, _)| !st.starts_with("TOC")).cloned().collect();
    assert_eq!(rest, before, "the document's own paragraphs are untouched");
}

#[test]
fn manual_table_replaces_a_field_table_and_back() {
    let mut s = doc();
    run(&mut s, "references.toc", json!({"levels": 3, "title": "Contents"}));
    run(&mut s, "references.manualToc", json!({}));
    assert_eq!(titles(&s), ["Table of Contents"], "one table, not two");
    assert!(toc_instrs(&s).is_empty());
    run(&mut s, "references.toc", json!({"levels": 3, "title": "Contents"}));
    assert_eq!(titles(&s), ["Contents"], "the field table replaces the manual one");
    assert_eq!(toc_instrs(&s).len(), 1);
    assert!(!paras(&s).iter().any(|(_, t)| t.starts_with("Type chapter title")), "{:?}", paras(&s));
}

#[test]
fn remove_table_of_contents_takes_a_manual_table_away_in_one_undo_step() {
    let mut s = doc();
    let before = paras(&s);
    run(&mut s, "references.manualToc", json!({}));
    let with = paras(&s);
    run(&mut s, "references.removeToc", json!({}));
    assert_eq!(paras(&s), before);
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(paras(&s), with, "one undo brings the whole table back");
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(paras(&s), before, "inserting it was one undo step");
}

#[test]
fn remove_leaves_a_lone_toc_heading_paragraph() {
    let mut s = doc();
    let p = para_mut(&mut s.doc.body[0]);
    p.props.style = Some("TOCHeading".into());
    let before = paras(&s);
    run(&mut s, "references.removeToc", json!({}));
    assert_eq!(paras(&s), before, "a TOC Heading with no entries after it is not a table");
}

fn gallery_entry(name: &str, title: &str, entry: &str) -> BuildingBlock {
    let mut src = Document::from_text(&format!("{title}\n{entry}"));
    for (b, st) in src.body.iter_mut().zip(["TOCHeading", "TOC1"]) {
        para_mut(b).props.style = Some(st.into());
    }
    BuildingBlock { name: name.into(), gallery: "tblOfContents".into(), category: "General".into(), blocks: src.body.to_vec(), ..Default::default() }
}

#[test]
fn a_documents_own_gallery_entry_inserts_by_name_and_replaces_the_table() {
    let mut s = doc();
    s.doc.glossary = vec![gallery_entry("House TOC", "Our Contents", "First entry"), gallery_entry("Other", "Other title", "x")];
    run(&mut s, "references.toc", json!({"levels": 3, "title": "Contents"}));
    run(&mut s, "references.toc", json!({"entry": "House TOC"}));
    assert_eq!(titles(&s), ["Our Contents"], "{:?}", paras(&s));
    assert!(paras(&s).iter().any(|(st, t)| st == "TOC1" && t == "First entry"));
    assert!(toc_instrs(&s).is_empty(), "the old field table is gone");
    let before = paras(&s);
    assert!(s.run("references.toc", &json!({"entry": "Nope"})).is_err(), "an unknown name is an error");
    assert_eq!(paras(&s), before, "and changes nothing");
}
