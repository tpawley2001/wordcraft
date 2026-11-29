//! Paragraph formatting kept in the piece table ([MS-DOC] §2.4.6.1 step 5): the Prm of the
//! piece that holds a paragraph's mark adds its paragraph sprms after the PAPX's own grpprl, so a
//! fast-saved file whose mark piece says sprmPIstd = 1 opens in that style (Word shows such a
//! paragraph in Heading 1, bold 14 pt). A sprmPIstd there replaces the paragraph properties set
//! before it (§2.6.2). Here the text and its mark share one piece; the two-piece shape of the real
//! files (the mark alone in a piece with its own Prm) needs `RichExtra::mark_piece_prm`.

use wordcraft_doc::props::Align;

use super::{RichExtra, RichSpec, grpprl, read, rich_doc_with};

const PISTD: u16 = 0x4600; // sprmPIstd
const PJC: u16 = 0x2461; // sprmPJc
const CFBOLD: u16 = 0x0835;
const CHPS: u16 = 0x4A43;

/// The first paragraph of "Title\r" with the given PAPX grpprl and Prm (`prcs` for a Prm1).
fn open(papx: Vec<u8>, prm: u16, prcs: Vec<Vec<u8>>) -> (wordcraft_doc::Document, wordcraft_doc::Paragraph) {
    let spec = RichSpec {
        text: "Title\r",
        styles: vec![
            (1, 0x0FFF, "Normal", Vec::new(), Vec::new()),
            (1, 0, "heading 1", Vec::new(), grpprl(&[(CFBOLD, &[1]), (CHPS, &28u16.to_le_bytes())])),
        ],
        fonts: vec!["Times New Roman"],
        chpx_runs: vec![(0, Vec::new())],
        papx_entries: vec![(0, 0, papx)],
    };
    let extra = RichExtra { prcs, prm, style_sti: vec![0, 1], ..Default::default() };
    let doc = read(&rich_doc_with(&spec, &extra)).expect("opens");
    let p = doc.body.first().and_then(|b| b.as_para().cloned()).expect("a paragraph");
    (doc, p)
}

fn prm1(index: u16) -> u16 {
    (index << 1) | 1
}

#[test]
fn a_style_in_the_mark_pieces_prm_applies() {
    let (doc, p) = open(Vec::new(), prm1(0), vec![grpprl(&[(PISTD, &1u16.to_le_bytes())])]);
    assert_eq!(p.text, "Title");
    assert_eq!(p.props.style.as_deref(), Some("Heading1"));
    let run = p.runs.first().expect("a run");
    let resolved = doc.styles.resolve_char(p.props.style.as_deref(), &run.props);
    assert_eq!((resolved.bold, resolved.size), (true, 14.0));
}

#[test]
fn the_prms_character_sprms_reach_the_mark() {
    let prc = grpprl(&[(PISTD, &1u16.to_le_bytes()), (CFBOLD, &[0x81]), (CHPS, &28u16.to_le_bytes())]);
    let (_, p) = open(Vec::new(), prm1(0), vec![prc]);
    assert_eq!(p.props.style.as_deref(), Some("Heading1"));
    assert_eq!(p.mark.size, Some(14.0));
}

#[test]
fn a_prm1_alignment_applies() {
    let (_, p) = open(Vec::new(), prm1(0), vec![grpprl(&[(PJC, &[1])])]);
    assert_eq!(p.props.align, Some(Align::Center));
    assert_eq!(p.props.style.as_deref(), Some("Normal"));
}

#[test]
fn a_prm0_alignment_applies() {
    // Prm0: isprm 0x05 (sprmPJc) in bits 1-7, operand 1 (centred) in bits 8-15.
    let (_, p) = open(Vec::new(), (0x05 << 1) | (1 << 8), Vec::new());
    assert_eq!(p.props.align, Some(Align::Center));
}

#[test]
fn an_unknown_style_in_the_prm_is_ignored() {
    let (_, p) = open(Vec::new(), prm1(0), vec![grpprl(&[(PISTD, &7u16.to_le_bytes())])]);
    assert_eq!(p.props.style.as_deref(), Some("Normal"));
}

#[test]
fn the_prms_style_replaces_the_papxs_alignment() {
    let (_, p) = open(grpprl(&[(PJC, &[2])]), prm1(0), vec![grpprl(&[(PISTD, &1u16.to_le_bytes())])]);
    assert_eq!(p.props.style.as_deref(), Some("Heading1"));
    assert_ne!(p.props.align, Some(Align::Right));
}

#[test]
fn the_prm_comes_after_the_papx() {
    let (_, p) = open(grpprl(&[(PJC, &[2])]), prm1(0), vec![grpprl(&[(PJC, &[1])])]);
    assert_eq!(p.props.align, Some(Align::Center));
}
