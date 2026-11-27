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
#[test]
fn intervals_are_twips() {
    for (pt, expected) in [(18.0, "360"), (36.0, "720"), (42.5, "850")] {
        let mut d = Document::new();
        d.settings.default_tab = pt;
        assert_eq!(val(&parsed(&d), "w:defaultTabStop"), expected);
    }
}
#[test]
fn compression_uses_legacy_enumeration() {
    use wordcraft_doc::CharSpacing as C;
    for (mode, expected) in [
        (C::DoNotCompress, "DontCompress"),
        (C::CompressPunctuation, "CompressPunctuation"),
        (C::CompressPunctuationAndJapaneseKana, "CompressPunctuationAndJapaneseKana"),
    ] {
        let mut d = Document::new();
        d.settings.char_spacing = mode;
        assert_eq!(val(&parsed(&d), "w:characterSpacingControl"), expected);
    }
}
