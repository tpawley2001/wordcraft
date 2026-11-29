//! Word gives the built-in "Default Paragraph Font" character style (id `DefaultParagraphFont`) and
//! the "No List" numbering style (id `NoList`) no formatting of their own: whatever a file puts
//! inside them is ignored (ECMA-376 Part 1 §17.7.4.17; measured in Microsoft 365 Word: a run styled
//! `DefaultParagraphFont` whose style says bold, italic, red, 20 pt is drawn plain 12 pt, while the
//! same formatting in an ordinary character style applies). Fixtures are hand-written.

use std::io::Write;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn package(body: &str, styles: &str) -> Vec<u8> {
    let root = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
    let doc = format!(r#"<?xml version="1.0"?><w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>"#);
    let styles = format!(r#"<?xml version="1.0"?><w:styles xmlns:w="{W}">{styles}</w:styles>"#);
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in [
        ("_rels/.rels", root.as_bytes()),
        ("word/document.xml", doc.as_bytes()),
        ("word/_rels/document.xml.rels", rels.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
    ] {
        zw.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
        zw.write_all(bytes).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

const NORMAL: &str = r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:rPr><w:sz w:val="24"/></w:rPr></w:style>"#;
const FORMATTING: &str = r#"<w:pPr><w:jc w:val="center"/></w:pPr><w:rPr><w:b/><w:i/><w:color w:val="FF0000"/><w:sz w:val="40"/></w:rPr>"#;
const BODY: &str = r#"<w:p><w:r><w:t>Plain</w:t></w:r></w:p><w:p><w:r><w:rPr><w:rStyle w:val="STYLE"/></w:rPr><w:t>Styled</w:t></w:r></w:p>"#;

/// A character style with id `id`, name `name` and [`FORMATTING`], and a run that uses it.
fn doc(id: &str, name: &str, default: bool) -> wordcraft_doc::Document {
    let flag = if default { r#" w:default="1""# } else { "" };
    let styles = format!(
        r#"{NORMAL}<w:style w:type="character"{flag} w:styleId="{id}"><w:name w:val="{name}"/>{FORMATTING}</w:style>"#
    );
    wordcraft_docx::read(&package(&BODY.replace("STYLE", id), &styles)).unwrap()
}

#[test]
fn default_paragraph_font_formatting_is_ignored() {
    let d = doc("DefaultParagraphFont", "Default Paragraph Font", true);
    let st = d.styles.get("DefaultParagraphFont").expect("the style is kept");
    assert_eq!(st.chr.bold, None, "Word draws the styled run not bold");
    assert_eq!(st.chr.italic, None, "not italic");
    assert_eq!(st.chr.size, None, "at Normal's 12 pt, not 20 pt");
    assert_eq!(st.chr, wordcraft_doc::CharProps::default(), "no character formatting at all");
    assert_eq!(st.para.align, None, "no paragraph formatting");
}

#[test]
fn default_paragraph_font_not_flagged_default_is_ignored_too() {
    // Word keys on the id, not on w:default.
    let d = doc("DefaultParagraphFont", "Default Paragraph Font", false);
    let st = d.styles.get("DefaultParagraphFont").unwrap();
    assert_eq!(st.chr, wordcraft_doc::CharProps::default());
}

#[test]
fn an_ordinary_character_style_keeps_its_formatting() {
    // Control: the same formatting under another id applies in Word (bold, italic, red, 20 pt).
    let d = doc("MyFont", "My Font", false);
    let st = d.styles.get("MyFont").unwrap();
    assert_eq!(st.chr.bold, Some(true));
    assert_eq!(st.chr.italic, Some(true));
    assert_eq!(st.chr.size, Some(20.0));
}

#[test]
fn no_list_numbering_style_formatting_is_ignored() {
    let styles = format!(
        r#"{NORMAL}<w:style w:type="numbering" w:default="1" w:styleId="NoList"><w:name w:val="No List"/><w:pPr><w:ind w:left="1440"/></w:pPr><w:rPr><w:b/></w:rPr></w:style>"#
    );
    let d = wordcraft_docx::read(&package("<w:p/>", &styles)).unwrap();
    let st = d.styles.get("NoList").expect("the style is kept");
    assert_eq!(st.chr, wordcraft_doc::CharProps::default());
    assert_eq!(st.para.indent_left, None);
}

#[test]
fn default_paragraph_font_saves_without_formatting() {
    let d = doc("DefaultParagraphFont", "Default Paragraph Font", true);
    let bytes = wordcraft_docx::write(&d).unwrap();
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut z.by_name("word/styles.xml").unwrap(), &mut xml).unwrap();
    let start = xml.find(r#"w:styleId="DefaultParagraphFont""#).expect("style written");
    let end = start + xml[start..].find("</w:style>").unwrap();
    let st = &xml[start..end];
    assert!(!st.contains("<w:b/>") && !st.contains("w:sz ") && !st.contains("<w:jc"), "{st}");
}
