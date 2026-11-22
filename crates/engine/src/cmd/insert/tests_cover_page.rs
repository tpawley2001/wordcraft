//! Insert › Cover Page: the cover page is one Cover Pages gallery content control (ECMA-376 Part 1
//! §17.5.2.11-13); inserting another replaces it and Remove Current Cover Page takes it away, as in Word.
use std::io::{Cursor, Write};

use serde_json::{Value, json};
use wordcraft_doc::{Block, ControlKind, Document, InlineObject, StoryRef};

use crate::Session;

fn run(s: &mut Session, id: &str, v: Value) -> Value {
    s.run(id, &v).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// Body content controls whose gallery is "Cover Pages".
fn covers(doc: &Document) -> usize {
    let mut n = 0;
    for block in doc.story(StoryRef::Body).unwrap() {
        if let Block::Para(p) = &**block {
            for o in &p.objects {
                if let InlineObject::ControlStart { control } = o
                    && matches!(&control.kind, ControlKind::Gallery { gallery, .. } if gallery == "Cover Pages")
                {
                    n += 1;
                }
            }
        }
    }
    n
}

fn body(s: &Session) -> String {
    s.doc.plain_text(StoryRef::Body)
}

fn session() -> Session {
    Session::new(Document::from_text("Body text"))
}

#[test]
fn a_cover_page_is_one_cover_pages_control_and_saves_as_one() {
    let mut s = session();
    run(&mut s, "insert.coverPage", json!({}));
    assert_eq!(covers(&s.doc), 1);
    assert!(body(&s).contains("Document Title") && body(&s).contains("Body text"));
    let back = wordcraft_docx::read(&wordcraft_docx::write(&s.doc).unwrap()).unwrap();
    assert_eq!(covers(&back), 1, "DOCX round trip keeps the Cover Pages control");
}

#[test]
fn inserting_another_cover_page_replaces_the_first() {
    let mut s = session();
    run(&mut s, "insert.coverPage", json!({"title": "First"}));
    run(&mut s, "insert.coverPage", json!({"title": "Second"}));
    assert_eq!(covers(&s.doc), 1);
    let text = body(&s);
    assert!(!text.contains("First"), "{text:?}");
    assert_eq!(text.matches("Second").count(), 1, "{text:?}");
    assert_eq!(text.matches("Body text").count(), 1, "{text:?}");
}

#[test]
fn remove_current_cover_page_leaves_the_body_as_it_was() {
    let mut s = session();
    run(&mut s, "insert.coverPage", json!({}));
    assert_eq!(run(&mut s, "insert.removeCoverPage", json!({}))["removed"], true);
    assert_eq!(covers(&s.doc), 0);
    assert_eq!(body(&s).trim(), "Body text");
}

#[test]
fn remove_is_one_undo_step() {
    let mut s = session();
    run(&mut s, "insert.coverPage", json!({}));
    run(&mut s, "insert.removeCoverPage", json!({}));
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(covers(&s.doc), 1);
    assert!(body(&s).contains("Document Title"));
}

#[test]
fn no_cover_page_changes_nothing() {
    let mut s = session();
    let before = s.doc.clone();
    assert_eq!(run(&mut s, "insert.removeCoverPage", json!({}))["removed"], false);
    assert!(s.doc == before);
}

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn docx(body: &str) -> Vec<u8> {
    let xml = format!(r#"<w:document xmlns:w="{W}"><w:body>{body}<w:sectPr/></w:body></w:document>"#);
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, value) in [("_rels/.rels", rels), ("word/document.xml", xml.as_str())] {
        z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(value.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn sdt(gallery: &str, content: &str) -> String {
    format!(
        r#"<w:sdt><w:sdtPr><w:id w:val="1"/><w:docPartObj><w:docPartGallery w:val="{gallery}"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent>{content}</w:sdtContent></w:sdt>"#
    )
}

const WORD_COVER: &str =
    r#"<w:p><w:r><w:t>Annual Report</w:t></w:r></w:p><w:p><w:r><w:t>Prepared by Ann</w:t></w:r><w:r><w:br w:type="page"/></w:r></w:p>"#;

#[test]
fn removes_and_replaces_a_cover_page_from_a_word_file() {
    let bytes = docx(&format!("{}<w:p><w:r><w:t>Body text</w:t></w:r></w:p>", sdt("Cover Pages", WORD_COVER)));
    let mut s = Session::new(wordcraft_docx::read(&bytes).unwrap());
    assert_eq!(covers(&s.doc), 1, "the reader keeps Word's cover page control");
    run(&mut s, "insert.coverPage", json!({"title": "New title"}));
    assert_eq!(covers(&s.doc), 1);
    assert!(!body(&s).contains("Annual Report") && body(&s).contains("New title"), "{:?}", body(&s));
    run(&mut s, "insert.removeCoverPage", json!({}));
    assert_eq!(body(&s).trim(), "Body text");
}

#[test]
fn other_gallery_controls_are_not_cover_pages() {
    let toc = r#"<w:p><w:r><w:t>Contents</w:t></w:r></w:p>"#;
    let bytes = docx(&format!("{}<w:p><w:r><w:t>Body text</w:t></w:r></w:p>", sdt("Table of Contents", toc)));
    let mut s = Session::new(wordcraft_docx::read(&bytes).unwrap());
    assert_eq!(run(&mut s, "insert.removeCoverPage", json!({}))["removed"], false);
    assert!(body(&s).contains("Contents"));
}

/// A Cover Pages gallery entry holding one paragraph of `text`, inserted with `behavior`.
fn cover_entry(text: &str, behavior: &str) -> wordcraft_doc::BuildingBlock {
    wordcraft_doc::BuildingBlock {
        name: "Mine".into(),
        gallery: "coverPg".into(),
        category: "General".into(),
        blocks: Document::from_text(text).body.to_vec(),
        behaviors: vec![behavior.into()],
        ..Default::default()
    }
}

#[test]
fn a_cover_entry_on_its_own_page_ends_in_a_page_break_and_is_one_cover_control() {
    for (behavior, breaks) in [("pg", true), ("content", false)] {
        let mut doc = Document::from_text("Body text");
        doc.glossary = vec![cover_entry("Our cover", behavior)];
        let mut s = Session::new(doc);
        run(&mut s, "insert.coverPage", json!({"entry": "Mine"}));
        let text = body(&s);
        let cover = text.split("Body text").next().unwrap_or("");
        assert_eq!(cover.contains('\u{000C}'), breaks, "{behavior}: {text:?}");
        assert_eq!(covers(&s.doc), 1, "{behavior}");
        // Remove Current Cover Page takes the entry and its page break away.
        run(&mut s, "insert.removeCoverPage", json!({}));
        assert_eq!(body(&s).trim_end(), "Body text", "{behavior}");
    }
}
