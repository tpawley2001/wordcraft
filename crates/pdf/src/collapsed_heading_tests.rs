//! "Collapsed by default" headings (#1745) on export: what a collapsed heading hides is left out
//! of the PDF, as in Word's own PDF of such a document (the model keeps the hidden paragraph).

use wordcraft_doc::props::ParaProps;
use wordcraft_doc::{Document, Paragraph, para_block};

use crate::*;

fn para(text: &str, props: ParaProps) -> std::sync::Arc<wordcraft_doc::Block> {
    let mut p = Paragraph::with_text(text, Default::default());
    p.props = props;
    para_block(p)
}

fn heading(text: &str, collapsed: bool) -> std::sync::Arc<wordcraft_doc::Block> {
    para(text, ParaProps { style: Some("Heading1".into()), collapsed: collapsed.then_some(true), ..ParaProps::default() })
}

#[test]
fn a_collapsed_headings_body_is_left_out_of_the_pdf() {
    let mut d = Document::new();
    d.body =
        vec![heading("HEADONE", true), para("HIDDENBODY", ParaProps::default()), heading("HEADTWO", false), para("SHOWNBODY", ParaProps::default())];
    // The extracted glyphs run together, line after line.
    let text: String = crate::tests::extract_text(&export(&d, &PdfOptions::default()).unwrap()).concat().split_whitespace().collect();
    assert_eq!(text, "HEADONEHEADTWOSHOWNBODY");
    assert_eq!(d.body.len(), 4, "the document keeps the hidden paragraph");
}
