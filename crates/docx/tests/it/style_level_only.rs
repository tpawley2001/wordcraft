//! A paragraph style whose `w:numPr` gives only a list level (`w:ilvl`, no `w:numId`; ECMA-376
//! Part 1 §17.3.1.19) and whose based-on chain names no list. Word's own default template has these
//! (Subtitle: level 2 with no list); Word shows no number for them and writes the style back
//! unchanged. A level-only style whose based-on style has a list keeps taking that list (Heading 2
//! based on a numbered Heading 1), as before.

use wordcraft_doc::{Block, Document};

use super::fixtures::zip;

const W_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Styles: Normal; Subtitle (level-only `ilvl 1`, no list anywhere in its chain); Heading1 (list 5
/// level 0); Heading2 (based on Heading1, level-only `ilvl 1`); Odd (level-only `ilvl 9`, which Word
/// reads as "no numbering").
fn package() -> Vec<u8> {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles {W_NS}><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Subtitle"><w:name w:val="Subtitle"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:numPr><w:ilvl w:val="1"/></w:numPr></w:pPr><w:rPr><w:i/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:numPr><w:numId w:val="5"/></w:numPr></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Heading1"/><w:qFormat/><w:pPr><w:numPr><w:ilvl w:val="1"/></w:numPr></w:pPr></w:style><w:style w:type="paragraph" w:styleId="Odd"><w:name w:val="Odd"/><w:basedOn w:val="Normal"/><w:pPr><w:numPr><w:ilvl w:val="9"/></w:numPr></w:pPr></w:style></w:styles>"#
    );
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering {W_NS}><w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="multilevel"/><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:pStyle w:val="Heading1"/><w:lvlText w:val="%1"/></w:lvl><w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:pStyle w:val="Heading2"/><w:lvlText w:val="%1.%2"/></w:lvl></w:abstractNum><w:num w:numId="5"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
    );
    let para = |style: &str, text: &str| format!(r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#);
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {W_NS}><w:body>{}{}{}{}</w:body></w:document>"#,
        para("Subtitle", "S001"),
        para("Heading1", "H001"),
        para("Heading2", "H002"),
        para("Odd", "O001"),
    );
    let rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{REL}/numbering" Target="numbering.xml"/></Relationships>"#
    );
    let root = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/></Relationships>"#
    );
    zip(&[
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/numbering.xml", numbering.as_bytes()),
    ])
}

/// The `<w:style …>…</w:style>` element with id `id` in the saved styles part.
fn saved_style(bytes: &[u8], id: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    std::io::Read::read_to_string(&mut z.by_name("word/styles.xml").unwrap(), &mut s).unwrap();
    let key = format!(r#"w:styleId="{id}""#);
    let at = s.find(&key).unwrap_or_else(|| panic!("style {id} not saved"));
    let start = s[..at].rfind("<w:style ").unwrap();
    let end = at + s[at..].find("</w:style>").unwrap() + "</w:style>".len();
    s[start..end].to_string()
}

/// The list (num id, level) the paragraph with `text` is in, after style resolution.
fn list_of(d: &Document, text: &str) -> Option<(u32, u8)> {
    let p = d
        .body
        .iter()
        .find_map(|b| match &**b {
            Block::Para(p) if p.text == text => Some(p),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no paragraph {text}"));
    let style = p.props.style.as_deref().unwrap_or("Normal");
    // Direct numbering, else the nearest style in the based-on chain (base first, the style last).
    let n = p.props.numbering.or_else(|| d.styles.chain(style).iter().rev().find_map(|s| s.para.numbering));
    n.map(|n| (n.num, n.level))
}

#[test]
fn a_level_only_style_with_no_list_is_saved_with_its_level() {
    let d = wordcraft_docx::read(&package()).unwrap();
    let out = wordcraft_docx::write(&d).unwrap();
    let st = saved_style(&out, "Subtitle");
    assert!(st.contains(r#"<w:numPr><w:ilvl w:val="1"/></w:numPr>"#), "Subtitle lost its level: {st}");
    assert!(!st.contains("w:numId"), "Subtitle must not gain a list: {st}");
}

#[test]
fn a_level_only_style_with_no_list_shows_no_number_before_and_after_a_save() {
    let d = wordcraft_docx::read(&package()).unwrap();
    assert_eq!(list_of(&d, "S001"), None);
    let d2 = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(list_of(&d2, "S001"), None);
}

#[test]
fn the_level_survives_two_saves() {
    let d = wordcraft_docx::read(&package()).unwrap();
    let once = wordcraft_docx::write(&d).unwrap();
    let twice = wordcraft_docx::write(&wordcraft_docx::read(&once).unwrap()).unwrap();
    assert_eq!(saved_style(&once, "Subtitle"), saved_style(&twice, "Subtitle"));
}

#[test]
fn a_level_only_style_based_on_a_list_still_takes_that_list() {
    let d = wordcraft_docx::read(&package()).unwrap();
    assert_eq!(list_of(&d, "H001"), Some((5, 0)));
    assert_eq!(list_of(&d, "H002"), Some((5, 1)));
    let d2 = wordcraft_docx::read(&wordcraft_docx::write(&d).unwrap()).unwrap();
    assert_eq!(list_of(&d2, "H002"), Some((5, 1)));
}

#[test]
fn a_level_word_reads_as_no_numbering_is_not_written_back() {
    let d = wordcraft_docx::read(&package()).unwrap();
    assert_eq!(list_of(&d, "O001"), None);
    let st = saved_style(&wordcraft_docx::write(&d).unwrap(), "Odd");
    assert!(!st.contains("w:numPr"), "{st}");
}
