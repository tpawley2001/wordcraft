//! Headers, Footers and Tables gallery entries (ECMA-376 §17.12 building blocks; gallery names from
//! ST_DocPartGallery §17.18.15): Insert › Header / Footer and Quick Tables insert the document's own
//! entries, a Headers or Footers entry goes into the section's header or footer (also from the
//! Building Blocks Organizer), and an unknown name changes nothing, as in Word.

use std::sync::Arc;

use serde_json::{Value, json};
use wordcraft_doc::{Block, BuildingBlock, Document, StoryRef, Table};

use crate::Session;

fn run(s: &mut Session, cmd: &str, v: Value) -> Value {
    s.run(cmd, &v).unwrap_or_else(|e| panic!("{cmd} {v}: {e:?}"))
}

/// A document building block holding one paragraph of `text`.
fn entry(name: &str, gallery: &str, text: &str) -> BuildingBlock {
    let src = Document::from_text(text);
    BuildingBlock { name: name.into(), gallery: gallery.into(), category: "General".into(), blocks: src.body.iter().cloned().collect(), ..Default::default() }
}

/// A Tables-gallery entry holding one `rows` x `cols` table.
fn table_entry(name: &str, rows: usize, cols: usize) -> BuildingBlock {
    BuildingBlock {
        name: name.into(),
        gallery: "tbls".into(),
        category: "General".into(),
        behaviors: vec!["p".into()],
        blocks: vec![Arc::new(Block::Table(Table::new(rows, cols, 300.0)))].into_iter().collect(),
        ..Default::default()
    }
}

fn session(entries: Vec<BuildingBlock>) -> Session {
    let mut doc = Document::from_text("Alpha");
    doc.glossary = entries;
    Session::new(doc)
}

fn part_text(s: &Session, id: &Value) -> String {
    s.doc.plain_text(StoryRef::Part(u32::try_from(id.as_u64().expect("a story id")).unwrap()))
}

fn body_tables(s: &Session) -> Vec<usize> {
    s.doc.body.iter().filter_map(|b| b.as_table()).map(|t| t.rows.len()).collect()
}

#[test]
fn a_header_entry_replaces_the_sections_header() {
    let mut s = session(vec![entry("Mine", "hdrs", "Our header text"), entry("Two", "hdrs", "Second header")]);
    let v = run(&mut s, "insert.header", json!({"entry": "Mine"}));
    assert_eq!(part_text(&s, &v["story"]), "Our header text");
    let w = run(&mut s, "insert.header", json!({"entry": "Two"}));
    assert_eq!(w["story"], v["story"], "the same header part is replaced, not a new one made");
    assert_eq!(part_text(&s, &w["story"]), "Second header");
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Alpha", "the body is untouched");
}

#[test]
fn a_footer_entry_replaces_the_sections_footer() {
    let mut s = session(vec![entry("Foot", "ftrs", "Our footer text")]);
    let v = run(&mut s, "insert.footer", json!({"entry": "Foot"}));
    assert_eq!(part_text(&s, &v["story"]), "Our footer text");
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Alpha");
}

#[test]
fn an_unknown_or_other_gallery_entry_changes_nothing() {
    // `Mine` is a Headers entry and `Part` a Quick Part: neither is a Footers or Tables entry.
    let mut s = session(vec![entry("Mine", "hdrs", "Our header text"), entry("Part", "docParts", "Quick part")]);
    let parts = s.doc.parts.len();
    for (cmd, name) in [("insert.header", "Nope"), ("insert.footer", "Mine"), ("table.quick", "Part"), ("table.quick", "Nope")] {
        assert!(s.run(cmd, &json!({"entry": name})).is_err(), "{cmd} {name}");
    }
    assert_eq!(s.doc.parts.len(), parts, "no header or footer part was made");
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Alpha");
    assert!(body_tables(&s).is_empty());
}

#[test]
fn a_quick_tables_entry_is_inserted_at_the_caret() {
    let mut s = session(vec![table_entry("Grid", 2, 3)]);
    run(&mut s, "table.quick", json!({"entry": "Grid"}));
    assert_eq!(body_tables(&s), [2]);
    assert!(s.doc.plain_text(StoryRef::Body).contains("Alpha"), "the paragraph that was there stays");
}

#[test]
fn the_organizer_puts_header_and_footer_entries_into_the_header_and_footer() {
    let mut s = session(vec![entry("Mine", "hdrs", "Our header text"), entry("Foot", "ftrs", "Our footer text")]);
    let list = run(&mut s, "insert.buildingBlocks", json!({}));
    let index = |name: &str| list["entries"].as_array().unwrap().iter().find(|e| e["name"] == name).unwrap()["index"].clone();
    let (h, f) = (index("Mine"), index("Foot"));
    run(&mut s, "insert.buildingBlocks", json!({"insert": h}));
    run(&mut s, "insert.buildingBlocks", json!({"insert": f}));
    assert_eq!(s.doc.plain_text(StoryRef::Body), "Alpha", "neither went into the body");
    let texts: Vec<String> = s.doc.parts.keys().map(|id| s.doc.plain_text(StoryRef::Part(*id))).collect();
    assert!(texts.iter().any(|t| t == "Our header text"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Our footer text"), "{texts:?}");
}
