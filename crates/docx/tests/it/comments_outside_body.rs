//! Word ignores comment anchors (`w:commentRangeStart`, `w:commentRangeEnd`, `w:commentReference`) in headers,
//! footers, footnotes and endnotes: the text stays, the comment is gone (measured in Microsoft 365 Word by
//! saving such a file again). ISO/IEC 29500-1 §17.13.4.3-.5. Fixtures are hand-written from the spec.

use std::io::{Read, Write};

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn anchored(id: u32, text: &str) -> String {
    format!(
        r#"<w:commentRangeStart w:id="{id}"/><w:r><w:t>{text}</w:t></w:r><w:commentRangeEnd w:id="{id}"/><w:r><w:commentReference w:id="{id}"/></w:r>"#
    )
}

/// A body comment (0) plus comment 1 anchored in `place`: "header", "footer", "footnote", "endnote" or "body".
fn docx(place: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string();
    let comments = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments {W}><w:comment w:id="0" w:author="Ann" w:initials="A"><w:p><w:r><w:t>BodyNote</w:t></w:r></w:p></w:comment><w:comment w:id="1" w:author="Ann" w:initials="A"><w:p><w:r><w:t>OtherNote</w:t></w:r></w:p></w:comment></w:comments>"#
    );
    let mut rels = format!(r#"<Relationship Id="rC" Type="{NS}/comments" Target="comments.xml"/>"#);
    let mut body = format!("<w:p>{}</w:p>", anchored(0, "BodyText"));
    let mut sect = String::new();
    let mut parts: Vec<(String, String)> = Vec::new();
    match place {
        "header" | "footer" => {
            let (tag, file, rid) = if place == "header" { ("hdr", "header1.xml", "rH") } else { ("ftr", "footer1.xml", "rF") };
            parts.push((
                format!("word/{file}"),
                format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{tag} {W}><w:p>{}</w:p></w:{tag}>"#, anchored(1, "StoryText")),
            ));
            rels.push_str(&format!(r#"<Relationship Id="{rid}" Type="{NS}/{place}" Target="{file}"/>"#));
            sect = format!(r#"<w:{place}Reference w:type="default" r:id="{rid}"/>"#);
        }
        "footnote" | "endnote" => {
            let (root_el, file, refr, mark) = if place == "footnote" {
                ("footnotes", "footnotes.xml", "footnoteReference", "footnoteRef")
            } else {
                ("endnotes", "endnotes.xml", "endnoteReference", "endnoteRef")
            };
            parts.push((
                format!("word/{file}"),
                format!(
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{root_el} {W}><w:{place} w:type="separator" w:id="-1"><w:p><w:r><w:separator/></w:r></w:p></w:{place}><w:{place} w:type="continuationSeparator" w:id="0"><w:p><w:r><w:continuationSeparator/></w:r></w:p></w:{place}><w:{place} w:id="1"><w:p><w:r><w:{mark}/></w:r>{}</w:p></w:{place}></w:{root_el}>"#,
                    anchored(1, "StoryText")
                ),
            ));
            rels.push_str(&format!(r#"<Relationship Id="rN" Type="{NS}/{root_el}" Target="{file}"/>"#));
            body.push_str(&format!(r#"<w:p><w:r><w:t>Ref</w:t></w:r><w:r><w:{refr} w:id="1"/></w:r></w:p>"#));
        }
        _ => body.push_str(&format!("<w:p>{}</w:p>", anchored(1, "StoryText"))),
    }
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W}><w:body>{body}<w:sectPr>{sect}</w:sectPr></w:body></w:document>"#
    );
    let drels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
    );
    let mut files = vec![
        ("_rels/.rels".to_string(), root),
        ("word/_rels/document.xml.rels".to_string(), drels),
        ("word/document.xml".to_string(), doc),
        ("word/comments.xml".to_string(), comments),
    ];
    files.extend(parts);
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in files {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(xml.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

/// All parts of a saved package whose name starts with `prefix`, concatenated.
fn parts(saved: &[u8], prefix: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(saved)).unwrap();
    let names: Vec<String> = z.file_names().filter(|n| n.starts_with(prefix) && n.ends_with(".xml")).map(String::from).collect();
    let mut all = String::new();
    for n in names {
        z.by_name(&n).unwrap().read_to_string(&mut all).unwrap();
    }
    all
}

#[test]
fn comments_in_headers_footers_and_notes_are_dropped_text_kept() {
    for (place, story_prefix) in [("header", "word/header"), ("footer", "word/footer"), ("footnote", "word/footnotes"), ("endnote", "word/endnotes")]
    {
        let d = wordcraft_docx::read(&docx(place)).unwrap();
        assert_eq!(d.comments.len(), 1, "{place}: only the body comment is kept");
        let saved = wordcraft_docx::write(&d).unwrap();
        let comments = parts(&saved, "word/comments.xml");
        assert!(comments.contains("BodyNote") && !comments.contains("OtherNote"), "{place}: {comments}");
        let story = parts(&saved, story_prefix);
        assert!(story.contains("StoryText"), "{place}: the anchored text stays: {story}");
        assert!(!story.contains("w:comment"), "{place}: no comment marks left: {story}");
        let body = parts(&saved, "word/document.xml");
        assert_eq!(body.matches("w:commentReference").count(), 1, "{place}: body comment kept");
    }
}

#[test]
fn two_body_comments_are_both_kept() {
    let d = wordcraft_docx::read(&docx("body")).unwrap();
    assert_eq!(d.comments.len(), 2);
    let saved = wordcraft_docx::write(&d).unwrap();
    let comments = parts(&saved, "word/comments.xml");
    assert!(comments.contains("BodyNote") && comments.contains("OtherNote"));
}
