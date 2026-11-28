//! An on/off property element's `w:val` (ST_OnOff, ECMA-376 Part 1 §22.9.2.7) as Word reads it.
//! Measured 2026-11-28 in Word for Microsoft 365 (16.0.20625): a run with `<w:b w:val="V"/>` and
//! `<w:caps w:val="V"/>` is plain only for V exactly `false`, `0` or `off`; every other value
//! (other letter case, surrounding spaces, `00`, `no`, `x`, the empty string) turns the property
//! on. Word drew `w:outline`, `w:emboss`, `w:imprint` and `w:vanish` with `w:val="FALSE"` on as well.

use wordcraft_doc::{Block, CharProps, Document};

/// A one-paragraph document whose single run "x" has `rpr` as its run properties.
fn docx(rpr: &str) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:rPr>{rpr}</w:rPr><w:t>x</w:t></w:r></w:p></w:body></w:document>"#
    );
    let ct = r#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let mut bytes = Vec::new();
    {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut bytes));
        for (name, data) in [("[Content_Types].xml", ct.to_string()), ("_rels/.rels", rels.to_string()), ("word/document.xml", doc)] {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, data.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }
    bytes
}

/// The run properties of the run that holds "x".
fn props(rpr: &str) -> CharProps {
    let d: Document = wordcraft_docx::read(&docx(rpr)).unwrap();
    let p = d
        .body
        .iter()
        .find_map(|b| match &**b {
            Block::Para(p) if p.text.contains('x') => Some(p.clone()),
            _ => None,
        })
        .expect("the paragraph is read");
    p.runs.iter().find(|r| r.len > 0).map(|r| r.props.clone()).unwrap_or_default()
}

/// Values Word reads as off.
const OFF: [&str; 3] = ["false", "0", "off"];
/// Values Word reads as on (measured): everything but the three exact words above.
const ON: [&str; 17] = ["true", "1", "on", "FALSE", "False", "fAlse", "TRUE", "True", " false", "false ", "Off", "OFF", "0 ", " 0", "00", "no", "x"];

#[test]
fn bold_is_off_only_for_false_0_and_off_exactly() {
    for v in OFF {
        assert_ne!(props(&format!(r#"<w:b w:val="{v}"/>"#)).bold, Some(true), "w:b w:val={v:?} reads off in Word");
    }
    for v in ON {
        assert_eq!(props(&format!(r#"<w:b w:val="{v}"/>"#)).bold, Some(true), "w:b w:val={v:?} reads on in Word");
    }
}

#[test]
fn an_empty_val_and_a_bare_element_read_on() {
    assert_eq!(props(r#"<w:b w:val=""/>"#).bold, Some(true));
    assert_eq!(props("<w:b/>").bold, Some(true));
}

#[test]
fn caps_follows_the_same_rule() {
    for v in OFF {
        assert_ne!(props(&format!(r#"<w:caps w:val="{v}"/>"#)).caps, Some(true), "w:caps w:val={v:?}");
    }
    for v in ["FALSE", "Off", " 0", "00"] {
        assert_eq!(props(&format!(r#"<w:caps w:val="{v}"/>"#)).caps, Some(true), "w:caps w:val={v:?}");
    }
}

#[test]
fn outline_emboss_and_hidden_with_upper_case_false_read_on() {
    let p = props(r#"<w:outline w:val="FALSE"/><w:emboss w:val="FALSE"/><w:vanish w:val="FALSE"/>"#);
    assert_eq!(p.outline, Some(true), "w:outline FALSE");
    assert_eq!(p.emboss, Some(true), "w:emboss FALSE");
    assert_eq!(p.hidden, Some(true), "w:vanish FALSE");
}
