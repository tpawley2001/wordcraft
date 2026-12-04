//! A paragraph or paragraph style naming a list the document doesn't define (a converted Word
//! 97-2003 file whose list table lacks the list) shows no number. Saving it as DOCX must not write
//! that dangling `w:numId`: a reader that follows Word gives an undefined list Word's default list,
//! so the paragraph would reopen numbered "1.".
use std::sync::Arc;
use wordcraft_doc::props::NumRef;
use wordcraft_doc::styles::{Style, StyleKind};
use wordcraft_doc::{Block, Document};

fn first_para(d: &Document) -> &wordcraft_doc::Paragraph {
    d.body.iter().find_map(|b| if let Block::Para(p) = &**b { Some(p) } else { None }).unwrap()
}

fn first_para_mut(d: &mut Document) -> &mut wordcraft_doc::Paragraph {
    d.body.iter_mut().find_map(|b| if let Block::Para(p) = Arc::make_mut(b) { Some(p) } else { None }).unwrap()
}

/// The list reference the paragraph ends up with: its own, else its style's.
fn effective_num(d: &Document) -> Option<NumRef> {
    let p = first_para(d);
    p.props.numbering.or_else(|| p.props.style.as_deref().and_then(|s| d.styles.find(s)).and_then(|s| s.para.numbering))
}

fn shows_label(d: &Document) -> bool {
    effective_num(d).is_some_and(|n| n.num != 0 && d.numbering.shows_label(n.num, n.level))
}

fn package_text(bytes: &[u8]) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
    let mut all = String::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        if f.name().ends_with(".xml") {
            let mut s = String::new();
            std::io::Read::read_to_string(&mut f, &mut s).unwrap();
            all.push_str(&s);
        }
    }
    all
}

#[test]
fn a_style_naming_an_undefined_list_reopens_unnumbered() {
    let mut d = Document::from_text("Table 3. System capacity");
    let style = Style {
        id: "TabTitle".into(),
        name: "Tab title".into(),
        kind: StyleKind::Paragraph,
        para: wordcraft_doc::props::ParaProps { numbering: Some(NumRef { num: 49, level: 0 }), ..Default::default() },
        ..Default::default()
    };
    Arc::make_mut(&mut d.styles).styles.push(style);
    first_para_mut(&mut d).props.style = Some("TabTitle".into());
    assert!(!shows_label(&d), "precondition: no label before saving");

    let bytes = wordcraft_docx::write(&d).unwrap();
    assert!(!package_text(&bytes).contains(r#"<w:numId w:val="49"/>"#), "the undefined list id is not written");
    let back = wordcraft_docx::read(&bytes).unwrap();
    assert_eq!(first_para(&back).text, "Table 3. System capacity");
    assert!(!shows_label(&back), "reopened: still no list number, got {:?}", effective_num(&back));
}

#[test]
fn a_paragraph_naming_an_undefined_list_reopens_unnumbered() {
    let mut d = Document::from_text("Plain text");
    first_para_mut(&mut d).props.numbering = Some(NumRef { num: 7, level: 2 });
    assert!(!shows_label(&d), "precondition: no label before saving");

    let bytes = wordcraft_docx::write(&d).unwrap();
    let xml = package_text(&bytes);
    assert!(!xml.contains(r#"<w:numId w:val="7"/>"#), "the undefined list id is not written");
    let back = wordcraft_docx::read(&bytes).unwrap();
    assert!(!shows_label(&back), "reopened: still no list number, got {:?}", effective_num(&back));
}
