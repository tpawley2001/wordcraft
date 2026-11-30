//! Word keeps at most 255 characters of a comment's or a revision's author and at most 9 of a comment's
//! initials (measured in Microsoft 365 Word: longer values open without repair and are clipped).
//! ISO/IEC 29500-1 §17.13.4.2, §17.13.5.18. Fixtures are hand-written from the spec.

use std::io::{Read, Write};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn docx(author: &str, initials: &str, ins_author: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}"><w:body><w:p><w:commentRangeStart w:id="0"/><w:r><w:t>Alpha</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r><w:ins w:id="5" w:author="{ins_author}" w:date="2026-01-01T00:00:00Z"><w:r><w:t xml:space="preserve"> Beta</w:t></w:r></w:ins></w:p></w:body></w:document>"#
    );
    let com = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments xmlns:w="{W}"><w:comment w:id="0" w:author="{author}" w:initials="{initials}" w:date="2026-01-01T00:00:00Z"><w:p><w:r><w:t>Note</w:t></w:r></w:p></w:comment></w:comments>"#
    );
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in [
        ("_rels/.rels", root.to_string()),
        ("word/_rels/document.xml.rels", rels.to_string()),
        ("word/document.xml", doc),
        ("word/comments.xml", com),
    ] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(xml.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn part(saved: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(saved)).unwrap();
    let mut xml = String::new();
    z.by_name(name).unwrap().read_to_string(&mut xml).unwrap();
    xml
}

fn attr(xml: &str, elem: &str, name: &str) -> String {
    let at = xml.find(&format!("<{elem} ")).unwrap_or_else(|| panic!("no {elem} in {xml}"));
    let tag = &xml[at..at + xml[at..].find('>').unwrap()];
    let key = format!("{name}=\"");
    let s = tag.find(&key).unwrap_or_else(|| panic!("no {name} in {tag}")) + key.len();
    tag[s..s + tag[s..].find('"').unwrap()].to_string()
}

/// (comment author length in the file, kept length) as Word measured it.
#[test]
fn comment_author_keeps_at_most_255_chars() {
    for (len, kept) in [(3, 3), (255, 255), (256, 255), (600, 255)] {
        let a = "x".repeat(len);
        let d = wordcraft_docx::read(&docx(&a, "AB", "Ann")).unwrap();
        let c = d.comments.values().next().expect("comment read");
        assert_eq!(c.author.chars().count(), kept, "read, author of {len}");
        let saved = wordcraft_docx::write(&d).unwrap();
        assert_eq!(attr(&part(&saved, "word/comments.xml"), "w:comment", "w:author").chars().count(), kept, "saved, author of {len}");
    }
}

#[test]
fn comment_initials_keep_at_most_9_chars() {
    for (ini, kept) in [("AB", "AB"), ("ABCDEFGHI", "ABCDEFGHI"), ("ABCDEFGHIJ", "ABCDEFGHI"), ("ABCDEFGHIJABCDEFGHIJ", "ABCDEFGHI")] {
        let d = wordcraft_docx::read(&docx("Ann", ini, "Ann")).unwrap();
        let c = d.comments.values().next().expect("comment read");
        assert_eq!(c.initials, kept, "read, initials {ini}");
        let saved = wordcraft_docx::write(&d).unwrap();
        assert_eq!(attr(&part(&saved, "word/comments.xml"), "w:comment", "w:initials"), kept, "saved, initials {ini}");
    }
}

#[test]
fn clipping_respects_char_boundaries() {
    // 10 two-byte characters: the 9 kept are whole characters.
    let d = wordcraft_docx::read(&docx(&"é".repeat(300), &"é".repeat(10), "Ann")).unwrap();
    let c = d.comments.values().next().unwrap();
    assert_eq!(c.initials, "é".repeat(9));
    assert_eq!(c.author, "é".repeat(255));
}

#[test]
fn revision_author_keeps_at_most_255_chars() {
    for (len, kept) in [(3, 3), (255, 255), (256, 255), (600, 255)] {
        let a = "y".repeat(len);
        let d = wordcraft_docx::read(&docx("Ann", "AB", &a)).unwrap();
        let r = d.revisions.iter().find(|r| r.author.starts_with('y')).expect("revision read");
        assert_eq!(r.author.chars().count(), kept, "read, revision author of {len}");
        let saved = wordcraft_docx::write(&d).unwrap();
        assert_eq!(attr(&part(&saved, "word/document.xml"), "w:ins", "w:author").chars().count(), kept, "saved, revision author of {len}");
    }
}
