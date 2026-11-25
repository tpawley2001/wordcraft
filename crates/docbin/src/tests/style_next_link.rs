//! #7352. A .doc style's "Style for following paragraph" (`StdfBase.istdNext`, [MS-DOC] §2.9.260)
//! and the link between a linked paragraph style and its character style
//! (`StdfPost2000.istdLink`, §2.9.261) are kept on open, so a DOCX saved from it has `w:next`
//! and `w:link`, as Word converts the same file. Both are zero-based style indexes; a style's
//! own index (next) or 0 (link) means none.

use super::{RichExtra, RichSpec, read, rich_doc_with};
use wordcraft_doc::Document;

type RawSpec = (u8, u16, &'static str, Vec<u8>, Vec<u8>);

/// Slots: 0 Normal, 1 "Heading A" (paragraph), 2 "Body A" (paragraph), 3 "Heading A Char"
/// (character), 4 "Note" (paragraph), 5 "Odd" (paragraph).
fn styles() -> Vec<RawSpec> {
    vec![
        (1, 0x0FFF, "Normal", Vec::new(), Vec::new()),
        (1, 0, "Heading A", Vec::new(), Vec::new()),
        (1, 0, "Body A", Vec::new(), Vec::new()),
        (2, 0x0FFF, "Heading A Char", Vec::new(), Vec::new()),
        (1, 0, "Note", Vec::new(), Vec::new()),
        (1, 0, "Odd", Vec::new(), Vec::new()),
    ]
}

fn open(next: Vec<u16>, link: Vec<u16>) -> Document {
    let spec = RichSpec {
        text: "x\r",
        styles: styles(),
        fonts: vec!["Times New Roman"],
        chpx_runs: vec![(0, Vec::new())],
        papx_entries: vec![(1, 1, Vec::new())],
    };
    let extra = RichExtra { style_next: next, style_link: link, ..Default::default() };
    read(&rich_doc_with(&spec, &extra)).expect("opens")
}

fn id(d: &Document, name: &str) -> String {
    d.styles.styles.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no style {name:?}")).id.clone()
}

fn next_of(d: &Document, name: &str) -> Option<String> {
    d.styles.styles.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no style {name:?}")).next.clone()
}

fn link_of(d: &Document, name: &str) -> Option<String> {
    d.styles.styles.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no style {name:?}")).linked.clone()
}

/// Word 97 shape (10-byte StdfBase): Heading A -> Body A; a style that names itself, 0x0FFF or a
/// slot past the end has no separate following style.
#[test]
fn next_paragraph_style_is_kept() {
    let d = open(vec![0, 2, 2, 0x0FFF, 0x0FFF, 0x0123], Vec::new());
    assert_eq!(next_of(&d, "Heading A"), Some(id(&d, "Body A")), "Heading A -> Body A");
    assert_eq!(next_of(&d, "Body A"), None, "its own index: same style");
    assert_eq!(next_of(&d, "Normal"), None, "Normal -> Normal");
    assert_eq!(next_of(&d, "Note"), None, "0x0FFF");
    assert_eq!(next_of(&d, "Odd"), None, "past the end");
    // The next style never becomes the base.
    let heading = d.styles.styles.iter().find(|s| s.name == "Heading A").unwrap();
    assert_eq!(heading.based_on, Some(id(&d, "Normal")));
}

/// Word 2000+ shape (18-byte base): Heading A and Heading A Char link to each other; a link to
/// itself, to a style of the same kind or past the end is dropped; 0 is no link.
#[test]
fn linked_paragraph_and_character_styles_are_kept() {
    let d = open(vec![0, 4, 2, 0x0FFF, 4, 5], vec![0, 3, 2, 1, 1, 0x0ABC]);
    assert_eq!(link_of(&d, "Heading A"), Some(id(&d, "Heading A Char")));
    assert_eq!(link_of(&d, "Heading A Char"), Some(id(&d, "Heading A")));
    assert_eq!(link_of(&d, "Normal"), None, "0 = not linked");
    assert_eq!(link_of(&d, "Body A"), None, "linked to itself");
    assert_eq!(link_of(&d, "Note"), None, "paragraph to paragraph");
    assert_eq!(link_of(&d, "Odd"), None, "past the end");
    // istdNext is read from the 18-byte base too.
    assert_eq!(next_of(&d, "Heading A"), Some(id(&d, "Note")));
    assert_eq!(next_of(&d, "Heading A Char"), None, "character styles have no following style");
    // The names still read after the longer base.
    assert!(d.styles.styles.iter().any(|s| s.name == "Heading A Char"));
}
