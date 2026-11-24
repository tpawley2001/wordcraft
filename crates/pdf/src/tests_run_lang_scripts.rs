//! Per-run languages in tagged PDF beyond the Latin case (#7438): East Asian text takes the run's
//! East Asian language, and text in the document's own language carries none of its own.

use std::sync::Arc;

use wordcraft_doc::{CharProps, Document, Paragraph, para_block};

use crate::*;

fn doc(runs: &[(&str, CharProps)]) -> Document {
    let mut d = Document::new();
    d.core.created = "2024-05-06T07:08:09Z".into();
    Arc::make_mut(&mut d.styles).default_chr.lang = Some("en-US".into());
    let mut p = Paragraph::with_text("", CharProps::default());
    for (t, c) in runs {
        p.append(Paragraph::with_text(t, c.clone()));
    }
    d.body = vec![para_block(p)];
    d
}

fn raw(d: &Document) -> String {
    String::from_utf8_lossy(&export(d, &PdfOptions { compress: false, ..Default::default() }).unwrap()).replace("/Lang (", "/Lang(")
}

#[test]
fn east_asian_text_takes_the_east_asian_language() {
    let ja = CharProps { lang: Some("en-US".into()), lang_ea: Some("ja-JP".into()), ..Default::default() };
    let r = raw(&doc(&[("Tokyo 東京", ja)]));
    assert!(r.contains("/Lang(ja-JP)"), "no /Lang(ja-JP) on the East Asian text");
}

#[test]
fn a_run_in_the_document_language_gets_no_span_language() {
    let plain = raw(&doc(&[("Hello world", CharProps::default())]));
    let en = CharProps { lang: Some("en-US".into()), ..Default::default() };
    let marked = raw(&doc(&[("Hello world", en)]));
    let count = |r: &str| r.matches("/Lang(en-US)").count();
    assert!(count(&plain) > 0, "the document language is written");
    assert_eq!(count(&marked), count(&plain), "a run in the document language adds no /Lang of its own");
}

#[test]
fn a_language_tag_a_pdf_cannot_carry_is_left_out() {
    let odd = CharProps { lang: Some("fr-FRé".into()), ..Default::default() };
    let r = raw(&doc(&[("bonjour", odd)]));
    assert!(!r.contains("fr-FR"), "a non-ASCII language tag is not written");
}
