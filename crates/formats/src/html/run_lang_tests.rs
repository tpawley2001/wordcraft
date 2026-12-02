//! A run's language through HTML (`lang` / `xml:lang`): read into the run's Latin, complex-script
//! or East Asian language by the tag, and written back on the run's `<span>` when it differs from
//! the document's. Ported from storytold/wordcraft#5148's HTML half.

use std::sync::Arc;

use wordcraft_doc::{Block, Document};

/// (text, lang, lang_bidi, lang_ea) of every body run, in order (empty runs skipped).
fn runs(doc: &Document) -> Vec<(String, Option<String>, Option<String>, Option<String>)> {
    fn walk(blocks: &[Arc<Block>], out: &mut Vec<(String, Option<String>, Option<String>, Option<String>)>) {
        for b in blocks {
            match &**b {
                Block::Para(p) => {
                    for (r, props) in p.run_ranges() {
                        let t = p.text[r].to_string();
                        if t.is_empty() {
                            continue;
                        }
                        out.push((t, props.lang.clone(), props.lang_bidi.as_deref().map(String::from), props.lang_ea.as_deref().map(String::from)));
                    }
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            walk(&cell.blocks, out);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(&doc.body, &mut out);
    out
}

/// The run containing `needle` (its whole text may be longer).
fn run_with(doc: &Document, needle: &str) -> (String, Option<String>, Option<String>, Option<String>) {
    runs(doc).into_iter().find(|r| r.0.contains(needle)).unwrap_or_else(|| panic!("no run with {needle:?} in {:?}", runs(doc)))
}

fn lang_of(doc: &Document, needle: &str) -> Option<String> {
    run_with(doc, needle).1
}

#[test]
fn span_lang_sets_the_run_language() {
    let doc = crate::html::import(r#"<html lang="en-US"><body><p>Hello <span lang="fr-FR">Bonjour</span></p></body></html>"#);
    assert_eq!(lang_of(&doc, "Bonjour").as_deref(), Some("fr-FR"));
    let hello = lang_of(&doc, "Hello");
    assert!(hello.is_none() || hello.as_deref() == Some("en-US"), "Hello got {hello:?}");
}

#[test]
fn lang_is_inherited_and_an_empty_one_clears_it() {
    let doc = crate::html::import(r#"<p lang="de-DE">Hallo <b>Welt</b> <span lang="">x</span></p>"#);
    assert_eq!(lang_of(&doc, "Hallo").as_deref(), Some("de-DE"));
    assert_eq!(lang_of(&doc, "Welt").as_deref(), Some("de-DE"));
    assert_eq!(lang_of(&doc, "x"), None);
}

#[test]
fn xml_lang_wins_over_lang() {
    let doc = crate::html::import(r#"<p><span lang="fr-FR" xml:lang="it-IT">Ciao</span></p>"#);
    assert_eq!(lang_of(&doc, "Ciao").as_deref(), Some("it-IT"));
}

#[test]
fn arabic_tag_goes_to_the_complex_script_language() {
    let doc = crate::html::import("<p><span lang=\"ar-SA\">مرحبا</span></p>");
    let r = run_with(&doc, "مرحبا");
    assert_eq!(r.2.as_deref(), Some("ar-SA"), "{r:?}");
    assert_eq!(r.1, None, "{r:?}");
}

#[test]
fn japanese_tag_goes_to_the_east_asian_language() {
    let doc = crate::html::import("<p><span lang=\"ja-JP\">日本</span></p>");
    let r = run_with(&doc, "日本");
    assert_eq!(r.3.as_deref(), Some("ja-JP"), "{r:?}");
}

#[test]
fn a_value_that_is_not_a_tag_is_ignored() {
    let doc = crate::html::import(r#"<p><span lang="x y&lt;">bad</span></p>"#);
    assert_eq!(lang_of(&doc, "bad"), None);
}

#[test]
fn root_lang_is_the_document_default() {
    let doc = crate::html::import(r#"<html lang="de-DE"><body><p>Hallo</p></body></html>"#);
    assert_eq!(doc.styles.default_chr.lang.as_deref(), Some("de-DE"));
}

const RTF: &str = r"{\rtf1\ansi\deflang1033{\fonttbl{\f0 Times New Roman;}}\f0\lang1033 Hello {\lang1036 Bonjour}\par}";

#[test]
fn export_writes_a_differing_run_language_on_its_span() {
    let doc = crate::rtf::import(RTF.as_bytes()).unwrap();
    let html = crate::html::export(&doc);
    let at = html.find("Bonjour").expect("Bonjour exported");
    let open = html[..at].rfind("<span").expect("Bonjour sits in a span");
    let tag = &html[open..at];
    assert!(tag.contains(r#"lang="fr-FR""#), "span before Bonjour: {tag}");
    let run_langs = html.matches(" lang=").count() - html.matches("<html lang=").count();
    assert_eq!(run_langs, 1, "only the French run carries lang: {html}");
}

#[test]
fn export_then_import_keeps_the_run_language() {
    let doc = crate::rtf::import(RTF.as_bytes()).unwrap();
    let back = crate::html::import(&crate::html::export(&doc));
    assert_eq!(lang_of(&back, "Bonjour").as_deref(), Some("fr-FR"));
}
