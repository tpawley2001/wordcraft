//! PDF bookmarks of numbered headings carry the heading's list label, as Word's PDF export
//! writes them: a Heading 1 numbered `1.` reads `1. Intro` in the outline, not `Intro`
//! (storytold/wordcraft#8276). The label is the one the page shows; the label's tab or space
//! suffix becomes one space, a level with no suffix joins the label to the text. Headings
//! without a list keep their plain text.

use std::sync::Arc;
use wordcraft_doc::numbering::LevelSuffix;
use wordcraft_doc::props::NumRef;
use wordcraft_doc::{CharProps, Document, ListKind, Paragraph, para_block};
use wordcraft_pdf::{PdfOptions, export};

/// A numbered list whose level 0 has `suffix`; returns its `num` id.
fn list(d: &mut Document, suffix: LevelSuffix) -> u32 {
    let numbering = Arc::make_mut(&mut d.numbering);
    let num = numbering.add_list(ListKind::Numbered);
    let aid = numbering.nums.iter().find(|n| n.id == num).map(|n| n.abstract_id).unwrap();
    let def = numbering.abstracts.iter_mut().find(|a| a.id == aid).unwrap();
    def.levels[0].suffix = suffix;
    num
}

fn heading(text: &str, num: Option<u32>) -> Arc<wordcraft_doc::Block> {
    let mut p = Paragraph::with_text(text, CharProps::default()).styled("Heading1");
    p.props.numbering = num.map(|num| NumRef { num, level: 0 });
    para_block(p)
}

/// The outline titles of an uncompressed, untagged export, in file order.
fn titles(d: &Document) -> Vec<String> {
    let raw = String::from_utf8_lossy(&export(d, &PdfOptions { compress: false, tagged: false, ..Default::default() }).unwrap()).into_owned();
    raw.split("/Title(").skip(1).filter_map(|s| s.split(')').next()).map(str::to_owned).collect()
}

#[test]
fn numbered_heading_bookmarks_start_with_their_label() {
    let mut d = Document::new();
    let num = list(&mut d, LevelSuffix::Tab);
    d.body = vec![
        heading("Intro", Some(num)),
        para_block(Paragraph::with_text("Body text", CharProps::default())),
        heading("Scope", Some(num)),
        heading("Plain", None),
    ];
    let t = titles(&d);
    assert!(t.iter().any(|t| t == "1. Intro"), "first numbered heading: {t:?}");
    assert!(t.iter().any(|t| t == "2. Scope"), "second numbered heading: {t:?}");
    assert!(t.iter().any(|t| t == "Plain"), "a heading without a list keeps its text: {t:?}");
    assert!(!t.iter().any(|t| t == "Intro" || t == "Scope"), "no bookmark without its number: {t:?}");
}

#[test]
fn a_space_suffix_is_one_space_and_no_suffix_joins_the_label() {
    let mut d = Document::new();
    let spaced = list(&mut d, LevelSuffix::Space);
    let joined = list(&mut d, LevelSuffix::Nothing);
    d.body = vec![heading("Alpha", Some(spaced)), heading("Beta", Some(joined))];
    let t = titles(&d);
    assert!(t.iter().any(|t| t == "1. Alpha"), "space suffix: {t:?}");
    assert!(t.iter().any(|t| t == "1.Beta"), "no suffix: {t:?}");
}
