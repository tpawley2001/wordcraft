//! A text-wrapping break's restart location (`w:br w:clear`, ECMA-376 Part 1 §17.3.3.1 and
//! ST_BrClear §17.18.3: `left`, `right`, `all`; `none` is the same as no attribute) and a
//! hyperlink's location in its target (`w:hyperlink w:docLocation`, §17.16.22) are kept through
//! open and save (#7112, #7123). Word keeps both on a no-edit save.

use std::io::{Read, Write};

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

/// A package whose body is `body` (a `w:sectPr` is added), with external link relationships
/// `rIdA` → https://example.com/a and `rIdB` → https://example.com/b.
fn package(body: &str) -> Vec<u8> {
    let files = [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_string(),
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string(),
        ),
        (
            "word/document.xml",
            format!(r#"<w:document {W_NS}><w:body>{body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/></w:sectPr></w:body></w:document>"#),
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdA" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/a" TargetMode="External"/><Relationship Id="rIdB" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com/b" TargetMode="External"/></Relationships>"#.to_string(),
        ),
    ];
    let mut bytes = Vec::new();
    {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
        for (name, data) in files {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }
    bytes
}

/// A part of a saved package, as text.
fn part(docx: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

/// Each `<w:br …>` start tag in `xml`.
fn breaks(xml: &str) -> Vec<&str> {
    xml.match_indices("<w:br")
        .filter(|(i, _)| matches!(xml.as_bytes().get(i + 5), Some(b' ' | b'/' | b'>')))
        .map(|(i, _)| &xml[i..i + xml[i..].find('>').unwrap() + 1])
        .collect()
}

/// The value of attribute `name` in start tag `tag`.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    Some(&tag[at..at + tag[at..].find('"')?])
}

/// `docx` opened and saved twice; the saved bodies.
fn saved_twice(docx: Vec<u8>) -> [String; 2] {
    let once = wordcraft_docx::write(&wordcraft_docx::read(&docx).unwrap()).unwrap();
    let twice = wordcraft_docx::write(&wordcraft_docx::read(&once).unwrap()).unwrap();
    [part(&once, "word/document.xml"), part(&twice, "word/document.xml")]
}

#[test]
fn text_wrapping_breaks_keep_their_clear_setting() {
    // (break as written, the w:clear the saved break must carry)
    let cases = [
        (r#"<w:br w:type="textWrapping" w:clear="all"/>"#, Some("all")),
        (r#"<w:br w:type="textWrapping" w:clear="left"/>"#, Some("left")),
        (r#"<w:br w:type="textWrapping" w:clear="right"/>"#, Some("right")),
        // `w:type` defaults to textWrapping (§17.3.3.1).
        (r#"<w:br w:clear="all"/>"#, Some("all")),
        (r#"<w:br w:type="textWrapping" w:clear="none"/>"#, None),
        ("<w:br/>", None),
    ];
    for (br, want) in cases {
        let body = format!("<w:p><w:r><w:t>Before</w:t>{br}<w:t>After</w:t></w:r></w:p>");
        for (round, xml) in saved_twice(package(&body)).iter().enumerate() {
            let tags = breaks(xml);
            assert_eq!(tags.len(), 1, "{br} round {round}: one break: {xml}");
            assert_eq!(attr(tags[0], "w:clear").filter(|c| *c != "none"), want, "{br} round {round}: {}", tags[0]);
            assert!(attr(tags[0], "w:type").is_none_or(|t| t == "textWrapping"), "{br} round {round}: {}", tags[0]);
            let (before, after) = xml.split_once(tags[0]).unwrap();
            assert!(before.contains(">Before<") && after.contains(">After<"), "{br} round {round}: text around the break: {xml}");
        }
    }
}

#[test]
fn breaks_in_one_paragraph_keep_their_own_clear_settings() {
    let body = r#"<w:p><w:r><w:t>A</w:t><w:br w:clear="left"/><w:t>B</w:t><w:br/><w:t>C</w:t><w:br w:clear="all"/><w:t>D</w:t></w:r></w:p>"#;
    for (round, xml) in saved_twice(package(body)).iter().enumerate() {
        let clears: Vec<Option<&str>> = breaks(xml).iter().map(|t| attr(t, "w:clear").filter(|c| *c != "none")).collect();
        assert_eq!(clears, [Some("left"), None, Some("all")], "round {round}: {xml}");
    }
}

#[test]
fn page_and_column_breaks_are_unchanged() {
    let body = r#"<w:p><w:r><w:t>A</w:t><w:br w:type="column"/><w:t>B</w:t></w:r></w:p><w:p><w:r><w:br w:type="page"/><w:t>C</w:t></w:r></w:p>"#;
    for (round, xml) in saved_twice(package(body)).iter().enumerate() {
        let tags = breaks(xml);
        assert!(tags.iter().all(|t| attr(t, "w:clear").is_none()), "round {round}: {xml}");
        assert!(xml.contains(r#"w:type="column""#), "round {round}: {xml}");
    }
}

/// Each `<w:hyperlink …>` start tag in `xml`.
fn links(xml: &str) -> Vec<&str> {
    xml.match_indices("<w:hyperlink ").map(|(i, _)| &xml[i..i + xml[i..].find('>').unwrap() + 1]).collect()
}

#[test]
fn hyperlinks_keep_their_doc_location() {
    let body = r#"<w:p><w:hyperlink r:id="rIdA" w:docLocation="sample-marker"><w:r><w:t>one</w:t></w:r></w:hyperlink><w:r><w:t> </w:t></w:r><w:hyperlink r:id="rIdA" w:docLocation="other"><w:r><w:t>two</w:t></w:r></w:hyperlink><w:r><w:t> </w:t></w:r><w:hyperlink r:id="rIdB"><w:r><w:t>three</w:t></w:r></w:hyperlink><w:r><w:t> </w:t></w:r><w:hyperlink w:anchor="_Top" w:docLocation="table"><w:r><w:t>four</w:t></w:r></w:hyperlink></w:p><w:bookmarkStart w:id="0" w:name="_Top"/><w:bookmarkEnd w:id="0"/>"#;
    for (round, xml) in saved_twice(package(body)).iter().enumerate() {
        let tags = links(xml);
        let locations: Vec<Option<&str>> = tags.iter().map(|t| attr(t, "w:docLocation")).collect();
        assert_eq!(locations, [Some("sample-marker"), Some("other"), None, Some("table")], "round {round}: {xml}");
        assert_eq!(attr(tags[3], "w:anchor"), Some("_Top"), "round {round}: {}", tags[3]);
        for (tag, text) in tags.iter().zip(["one", "two", "three", "four"]) {
            let rest = &xml[xml.find(tag).unwrap()..];
            let inner = &rest[..rest.find("</w:hyperlink>").unwrap()];
            assert!(inner.contains(&format!(">{text}<")), "round {round}: {text} inside its own link: {xml}");
        }
    }
}

#[test]
fn doc_location_keeps_word_s_255_character_limit() {
    // Word keeps at most 255 characters of w:docLocation ([MS-OI29500] note on §17.16.22).
    let long = "x".repeat(300);
    let body = format!(r#"<w:p><w:hyperlink r:id="rIdA" w:docLocation="{long}"><w:r><w:t>link</w:t></w:r></w:hyperlink></w:p>"#);
    for (round, xml) in saved_twice(package(&body)).iter().enumerate() {
        let tags = links(xml);
        assert_eq!(tags.len(), 1, "round {round}: {xml}");
        let kept = attr(tags[0], "w:docLocation").unwrap_or("");
        assert!(kept.len() <= 255 && "x".repeat(300).starts_with(kept), "round {round}: {} chars", kept.len());
    }
}
