//! Arabic kashida justification (`w:jc` `lowKashida`, `mediumKashida`, `highKashida`, ISO 29500
//! §17.18.44) keeps its level through open and save; `both` and `distribute` stay as they are.
//! Fixtures are hand-written from the spec.

use std::io::{Read, Write};
use std::sync::Arc;

use wordcraft_doc::props::{Align, Kashida, ParaProps};
use wordcraft_doc::styles::{Style, StyleKind};
use wordcraft_doc::{CharProps, Document, Paragraph, para_block};

fn docx(body: &str) -> Vec<u8> {
    let root = r#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
    );
    let mut zw = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in [("_rels/.rels", root.to_string()), ("word/document.xml", doc)] {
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

const VALUES: [(&str, Align, Option<Kashida>); 5] = [
    ("both", Align::Justify, None),
    ("lowKashida", Align::Justify, Some(Kashida::Low)),
    ("mediumKashida", Align::Justify, Some(Kashida::Medium)),
    ("highKashida", Align::Justify, Some(Kashida::High)),
    ("distribute", Align::Distribute, None),
];

#[test]
fn jc_kashida_levels_read_and_save_unchanged() {
    for (val, align, kashida) in VALUES {
        let body = format!(r#"<w:p><w:pPr><w:bidi/><w:jc w:val="{val}"/></w:pPr><w:r><w:t>كتب</w:t></w:r></w:p>"#);
        let d = wordcraft_docx::read(&docx(&body)).unwrap();
        let p = &d.body[0].as_para().unwrap().props;
        assert_eq!((p.align, p.kashida), (Some(align), kashida), "{val}");
        let saved = wordcraft_docx::write(&d).unwrap();
        let xml = part(&saved, "word/document.xml");
        assert!(xml.contains(&format!(r#"<w:jc w:val="{val}"/>"#)), "{val} saved as: {xml}");
        let again = wordcraft_docx::read(&saved).unwrap();
        let q = &again.body[0].as_para().unwrap().props;
        assert_eq!((q.align, q.kashida), (Some(align), kashida), "{val} after a save");
    }
}

#[test]
fn a_paragraph_styles_kashida_level_round_trips() {
    let mut d = Document::new();
    d.body = vec![para_block(Paragraph::with_text("كتب", CharProps::default()))];
    Arc::make_mut(&mut d.styles).upsert(Style {
        id: "Stretched".into(),
        name: "Stretched".into(),
        kind: StyleKind::Paragraph,
        para: ParaProps { align: Some(Align::Justify), kashida: Some(Kashida::Medium), ..Default::default() },
        ..Default::default()
    });
    let saved = wordcraft_docx::write(&d).unwrap();
    assert!(part(&saved, "word/styles.xml").contains(r#"<w:jc w:val="mediumKashida"/>"#));
    let r = wordcraft_docx::read(&saved).unwrap();
    let st = r.styles.get("Stretched").unwrap();
    assert_eq!((st.para.align, st.para.kashida), (Some(Align::Justify), Some(Kashida::Medium)));
}

/// A paragraph's own `both` over a kashida style is plain justification, not the style's level.
#[test]
fn own_alignment_replaces_the_styles_kashida_level() {
    let style = ParaProps { align: Some(Align::Justify), kashida: Some(Kashida::High), ..Default::default() };
    let own = ParaProps { align: Some(Align::Justify), ..Default::default() };
    assert_eq!(style.clone().overlaid(&own).kashida, None);
    assert_eq!(style.overlaid(&ParaProps::default()).kashida, Some(Kashida::High));
}
