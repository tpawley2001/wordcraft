//! Synthetic cases authored for this project; no external fixture content.
use super::export;
use crate::xml::El;
use wordcraft_doc::Document;

fn parsed(doc: &Document) -> El {
    let root = El { name: "w:docPr".into(), attrs: vec![("xmlns:w".into(), crate::flat::W2003_NS.into())], kids: export(doc) };
    crate::xml::parse_ns(root.to_xml().as_bytes(), &[("w", crate::flat::W2003_NS)]).unwrap()
}
fn val<'a>(root: &'a El, name: &'a str) -> &'a str {
    let nodes: Vec<_> = root.children(name).collect();
    assert_eq!(nodes.len(), 1, "one {name}, got {}", root.to_xml());
    nodes[0].attr("w:val").unwrap()
}
fn on(root: &El, name: &str) {
    let nodes: Vec<_> = root.children(name).collect();
    assert_eq!(nodes.len(), 1, "one {name}, got {}", root.to_xml());
    assert!(matches!(nodes[0].attr("w:val"), None | Some("on")));
}
#[test]
fn enabled_hyphenation_and_caps_rule_are_explicit() {
    let mut d = Document::new();
    d.settings.auto_hyphenation = true;
    d.settings.hyphenate_caps = false;
    let r = parsed(&d);
    on(&r, "w:autoHyphenation");
    on(&r, "w:doNotHyphenateCaps");
}
#[test]
fn zone_is_twips_and_limit_is_a_count() {
    let mut d = Document::new();
    d.settings.hyphenation_zone = 12.5;
    d.settings.consecutive_hyphen_limit = 3;
    let r = parsed(&d);
    assert_eq!(val(&r, "w:hyphenationZone"), "250");
    assert_eq!(val(&r, "w:consecutiveHyphenLimit"), "3");
}
#[test]
fn disabled_settings_are_not_enabled() {
    let d = Document::new();
    let r = parsed(&d);
    assert!(r.child("w:autoHyphenation").is_none());
    assert!(r.child("w:doNotHyphenateCaps").is_none());
}
