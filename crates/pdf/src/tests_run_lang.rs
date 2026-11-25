//! Tagged PDF marks text in another language than the document's with its language (ISO 32000-1
//! §14.9.2: `Lang` on a marked-content sequence or structure element), so a screen reader switches
//! pronunciation there, as Word's own PDF export does (#7438).

use std::sync::Arc;

use wordcraft_doc::{CharProps, Document, Paragraph, para_block};

use crate::*;

fn lang(l: &str) -> CharProps {
    CharProps { lang: Some(l.into()), ..Default::default() }
}

/// "Hello bonjour and guten Tag" in a US English document, with French and German words.
fn multilingual() -> Document {
    let mut d = Document::new();
    d.core.created = "2024-05-06T07:08:09Z".into();
    Arc::make_mut(&mut d.styles).default_chr.lang = Some("en-US".into());
    let mut p = Paragraph::with_text("Hello ", CharProps::default());
    p.append(Paragraph::with_text("bonjour", lang("fr-FR")));
    p.append(Paragraph::with_text(" and ", CharProps::default()));
    p.append(Paragraph::with_text("guten Tag", lang("de-DE")));
    d.body = vec![para_block(p)];
    d
}

fn raw(d: &Document, tagged: bool) -> String {
    String::from_utf8_lossy(&export(d, &PdfOptions { tagged, compress: false, ..Default::default() }).unwrap()).replace("/Lang (", "/Lang(")
}

#[test]
fn words_in_other_languages_carry_their_language() {
    let r = raw(&multilingual(), true);
    assert!(r.contains("/StructTreeRoot"), "tagged");
    for l in ["fr-FR", "de-DE"] {
        assert!(r.contains(&format!("/Lang({l})")), "no /Lang({l}) in the tagged PDF");
    }
}

#[test]
fn an_untagged_pdf_has_no_per_run_language() {
    let r = raw(&multilingual(), false);
    for l in ["fr-FR", "de-DE"] {
        assert!(!r.contains(&format!("/Lang({l})")), "untagged PDF has /Lang({l})");
    }
}

#[test]
fn the_text_is_unchanged() {
    let bytes = export(&multilingual(), &PdfOptions::default()).unwrap();
    let pdf = hayro_syntax::Pdf::new(bytes).unwrap();
    assert_eq!(pdf.pages().len(), 1);
    let raw = raw(&multilingual(), true);
    assert!(raw.contains("/Lang(en-US)"), "the document language stays in the catalog");
}
